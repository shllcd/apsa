use proc_macro2::Span;
use quote::format_ident;
use syn::ext::IdentExt;
use syn::meta::ParseNestedMeta;
use syn::{
    Attribute, Data, DataEnum, DeriveInput, Expr, ExprLit, Fields, GenericArgument, Generics, Ident, Lit, LitStr, Member, PathArguments,
    Type, parse_quote,
};

pub const MAX_OPTIONAL_FIELDS: usize = 64;

#[derive(Default)]
pub struct ContainerAttrs {
    pub transparent: bool,
    pub krate: Option<syn::Path>,
}

#[derive(Default)]
pub struct FieldAttrs {
    pub default: bool,
    pub skip: bool,
    pub unknown: bool,
    pub with: Option<syn::Path>,
}

pub struct NewtypeField {
    pub member: Member,
    pub ty: Type,
    pub with: Option<syn::Path>,
}

pub struct FieldInfo {
    pub member: Member,
    pub ty: Type,
    pub optional_inner: Option<Type>,
    pub attrs: FieldAttrs,
    pub binding: Ident,
}

impl FieldInfo {
    pub fn wire_ty(&self) -> &Type {
        self.optional_inner.as_ref().unwrap_or(&self.ty)
    }
}

pub struct FieldSet {
    pub fields: Vec<FieldInfo>,
}

impl FieldSet {
    pub fn wired(&self) -> impl Iterator<Item = &FieldInfo> {
        self.fields.iter().filter(|field| !field.attrs.skip && !field.attrs.unknown)
    }

    pub fn unknown(&self) -> Option<&FieldInfo> {
        self.fields.iter().find(|field| field.attrs.unknown)
    }

    pub fn optional_bits(&self) -> impl Iterator<Item = (u32, &FieldInfo)> {
        self.wired().filter(|field| field.optional_inner.is_some()).zip(0..).map(|(field, bit)| (bit, field))
    }
}

pub enum VariantKind {
    Unit,
    Newtype(Box<NewtypeField>),
    Fields(FieldSet),
}

pub struct VariantInfo {
    pub ident: Ident,
    pub kind: VariantKind,
    pub is_other: bool,
    pub index: u32,
}

impl VariantInfo {
    pub fn holds_index(&self) -> bool {
        self.is_other && matches!(self.kind, VariantKind::Newtype(_))
    }
}

pub enum Body {
    Transparent(Box<NewtypeField>),
    Struct(FieldSet),
    Enum(Vec<VariantInfo>),
}

pub fn container_attrs(attrs: &[Attribute]) -> syn::Result<ContainerAttrs> {
    let mut parsed = ContainerAttrs::default();
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("codec")) {
        attr.parse_nested_meta(|meta| container_attr(&mut parsed, &meta))?;
    }
    Ok(parsed)
}

fn container_attr(parsed: &mut ContainerAttrs, meta: &ParseNestedMeta<'_>) -> syn::Result<()> {
    if meta.path.is_ident("transparent") {
        parsed.transparent = true;
    } else if meta.path.is_ident("crate") {
        parsed.krate = Some(meta.value()?.parse::<LitStr>()?.parse()?);
    } else {
        return Err(meta.error("expected `transparent` or `crate`"));
    }
    Ok(())
}

pub fn body(input: &DeriveInput, attrs: &ContainerAttrs) -> syn::Result<Body> {
    match &input.data {
        Data::Struct(data) => {
            if attrs.transparent {
                let mut fields = data.fields.iter();
                let (Some(field), None) = (fields.next(), fields.next()) else {
                    return Err(syn::Error::new_spanned(&input.ident, "#[codec(transparent)] needs a struct with exactly one field"));
                };
                let member = field.ident.as_ref().map_or_else(|| Member::Unnamed(0.into()), |ident| Member::Named(ident.clone()));
                check_no_128(&field.ty)?;
                return Ok(Body::Transparent(Box::new(newtype_field(field, member)?)));
            }
            Ok(Body::Struct(field_set(&data.fields)?))
        }
        Data::Enum(data) => Ok(Body::Enum(variants(&input.ident, data)?)),
        Data::Union(data) => Err(syn::Error::new_spanned(data.union_token, "apsa_codec does not support unions")),
    }
}

fn variants(ident: &Ident, data: &DataEnum) -> syn::Result<Vec<VariantInfo>> {
    let pinned = data
        .variants
        .iter()
        .map(|variant| variant.discriminant.as_ref().map(|(_, expr)| pinned_index(expr)).transpose())
        .collect::<syn::Result<Vec<_>>>()?;
    let mut next = 0u32;
    let mut variants = Vec::with_capacity(data.variants.len());
    for (variant, pinned) in data.variants.iter().zip(pinned) {
        let index = match pinned {
            Some(index) => index,
            None => next,
        };
        next = index.checked_add(1).ok_or_else(|| syn::Error::new_spanned(variant, "variant index overflows u32"))?;
        let is_other = variant_is_other(&variant.attrs)?;
        let kind = variant_kind(&variant.fields)?;
        validate_variant(variant, &kind, is_other)?;
        variants.push(VariantInfo { ident: variant.ident.clone(), kind, is_other, index });
    }
    for (position, variant) in variants.iter().enumerate() {
        if variants[..position].iter().any(|earlier| earlier.index == variant.index) {
            let message = format!("variant index {} is already used", variant.index);
            return Err(syn::Error::new_spanned(&data.variants[position], message));
        }
    }
    if variants.iter().filter(|variant| variant.is_other).count() > 1 {
        return Err(syn::Error::new_spanned(ident, "only one variant may be #[codec(other)]"));
    }
    Ok(variants)
}

fn validate_variant(variant: &syn::Variant, kind: &VariantKind, is_other: bool) -> syn::Result<()> {
    if !is_other {
        return Ok(());
    }
    match kind {
        VariantKind::Unit => Ok(()),
        VariantKind::Newtype(inner) if is_other_index_type(&inner.ty) => Ok(()),
        _ => Err(syn::Error::new_spanned(variant, "#[codec(other)] requires a unit variant or one holding a u8, u16 or u32")),
    }
}

fn is_other_index_type(ty: &Type) -> bool {
    let Type::Path(path) = ty else { return false };
    path.qself.is_none() && path.path.get_ident().is_some_and(|ident| matches!(ident.to_string().as_str(), "u8" | "u16" | "u32"))
}

fn variant_kind(fields: &Fields) -> syn::Result<VariantKind> {
    match fields {
        Fields::Unit => Ok(VariantKind::Unit),
        Fields::Unnamed(unnamed) if unnamed.unnamed.len() == 1 => {
            let field = unnamed.unnamed.first().ok_or_else(|| syn::Error::new_spanned(unnamed, "missing field"))?;
            check_no_128(&field.ty)?;
            Ok(VariantKind::Newtype(Box::new(newtype_field(field, Member::Unnamed(0.into()))?)))
        }
        fields => Ok(VariantKind::Fields(field_set(fields)?)),
    }
}

fn pinned_index(expr: &Expr) -> syn::Result<u32> {
    match expr {
        Expr::Lit(ExprLit { lit: Lit::Int(int), .. }) => int.base10_parse(),
        _ => Err(syn::Error::new_spanned(expr, "a variant discriminant must be an integer literal")),
    }
}

fn field_attrs(attrs: &[Attribute]) -> syn::Result<FieldAttrs> {
    let mut parsed = FieldAttrs::default();
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("codec")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("default") {
                parsed.default = true;
            } else if meta.path.is_ident("skip") {
                parsed.skip = true;
            } else if meta.path.is_ident("unknown") {
                parsed.unknown = true;
            } else if meta.path.is_ident("with") {
                parsed.with = Some(meta.value()?.parse::<LitStr>()?.parse()?);
            } else {
                return Err(meta.error("expected `default`, `skip`, `unknown` or `with`"));
            }
            Ok(())
        })?;
    }
    Ok(parsed)
}

fn newtype_field(field: &syn::Field, member: Member) -> syn::Result<NewtypeField> {
    let attrs = field_attrs(&field.attrs)?;
    if attrs.default || attrs.skip || attrs.unknown {
        return Err(syn::Error::new_spanned(field, "a transparent field only supports #[codec(with = \"...\")]"));
    }
    Ok(NewtypeField { member, ty: field.ty.clone(), with: attrs.with })
}

fn variant_is_other(attrs: &[Attribute]) -> syn::Result<bool> {
    let mut is_other = false;
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("codec")) {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("other") {
                is_other = true;
                Ok(())
            } else {
                Err(meta.error("expected `other`"))
            }
        })?;
    }
    Ok(is_other)
}

fn field_set(fields: &Fields) -> syn::Result<FieldSet> {
    let mut infos = Vec::with_capacity(fields.len());
    for (index, field) in fields.iter().enumerate() {
        let attrs = field_attrs(&field.attrs)?;
        let (member, binding) = match &field.ident {
            Some(ident) => (Member::Named(ident.clone()), format_ident!("__field_{}", ident.unraw())),
            None => (Member::Unnamed(index.into()), format_ident!("__field_{index}")),
        };
        let optional_inner = option_inner(&field.ty).cloned();
        if attrs.default && optional_inner.is_some() {
            let message = "optional fields are already absent when missing; drop #[codec(default)]";
            return Err(syn::Error::new_spanned(field, message));
        }
        if attrs.unknown && (attrs.default || attrs.skip || attrs.with.is_some() || index + 1 != fields.len()) {
            return Err(syn::Error::new_spanned(field, "#[codec(unknown)] goes alone on the last field"));
        }
        if attrs.skip && attrs.with.is_some() {
            return Err(syn::Error::new_spanned(field, "#[codec(skip)] cannot be combined with #[codec(with)]"));
        }
        if !attrs.skip {
            check_no_128(&field.ty)?;
        }
        infos.push(FieldInfo { member, ty: field.ty.clone(), optional_inner, attrs, binding });
    }
    let set = FieldSet { fields: infos };
    let optional_count = set.optional_bits().count();
    if optional_count > MAX_OPTIONAL_FIELDS {
        let message = format!("at most {MAX_OPTIONAL_FIELDS} Option fields fit the presence mask, found {optional_count}");
        return Err(syn::Error::new(Span::call_site(), message));
    }
    Ok(set)
}

fn option_inner(ty: &Type) -> Option<&Type> {
    let Type::Path(path) = ty else { return None };
    if path.qself.is_some() {
        return None;
    }
    let segment = path.path.segments.last()?;
    if segment.ident != "Option" {
        return None;
    }
    let PathArguments::AngleBracketed(args) = &segment.arguments else { return None };
    match args.args.first() {
        Some(GenericArgument::Type(inner)) if args.args.len() == 1 => Some(inner),
        _ => None,
    }
}

fn check_no_128(ty: &Type) -> syn::Result<()> {
    struct Finder(Option<Span>);
    impl<'ast> syn::visit::Visit<'ast> for Finder {
        fn visit_type_path(&mut self, path: &'ast syn::TypePath) {
            if path.qself.is_none()
                && let Some(segment) = path.path.segments.last()
                && matches!(segment.ident.to_string().as_str(), "i128" | "u128")
            {
                self.0 = Some(segment.ident.span());
            }
            syn::visit::visit_type_path(self, path);
        }
    }
    let mut finder = Finder(None);
    syn::visit::Visit::visit_type(&mut finder, ty);
    match finder.0 {
        Some(span) => Err(syn::Error::new(span, "apsa_codec does not support i128 or u128")),
        None => Ok(()),
    }
}

pub fn with_bound(generics: &Generics, bound: &proc_macro2::TokenStream) -> Generics {
    let mut generics = generics.clone();
    for param in &mut generics.params {
        if let syn::GenericParam::Type(param) = param {
            param.bounds.push(parse_quote!(#bound));
        }
    }
    generics
}
