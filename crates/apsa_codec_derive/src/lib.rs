use proc_macro::TokenStream;
use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::ext::IdentExt;
use syn::{Data, DeriveInput, parse_macro_input};

mod codec;
mod parse;

use parse::{body, container_attrs};

#[proc_macro_derive(Encode, attributes(codec))]
pub fn derive_encode(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(&input, false).unwrap_or_else(syn::Error::into_compile_error).into()
}

#[proc_macro_derive(Decode, attributes(codec))]
pub fn derive_decode(input: TokenStream) -> TokenStream {
    let input = parse_macro_input!(input as DeriveInput);
    expand(&input, true).unwrap_or_else(syn::Error::into_compile_error).into()
}

fn expand(input: &DeriveInput, is_decode: bool) -> syn::Result<TokenStream2> {
    if let Some(param) = input.generics.const_params().next() {
        return Err(syn::Error::new_spanned(param, "apsa_codec does not support const generics"));
    }
    let attrs = container_attrs(&input.attrs)?;
    if attrs.transparent && !matches!(input.data, Data::Struct(_)) {
        return Err(syn::Error::new_spanned(&input.ident, "#[codec(transparent)] only applies to a struct with one field"));
    }
    let body = body(input, &attrs)?;
    let name = input.ident.unraw().to_string();
    let expanded = if is_decode { codec::expand_decode(input, &name, &body) } else { codec::expand_encode(input, &body) };
    let krate = attrs.krate.map_or_else(|| quote!(::apsa_codec), |path| quote!(#path));
    Ok(quote! {
        const _: () = {
            use #krate as __codec;
            #expanded
        };
    })
}
