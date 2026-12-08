use apsa_idl::{Annotation, AnnotationKind, Backing, Enum, Field, Struct, Union};

use crate::error::BuildError;
use crate::naming::{rust_ident, rust_string};

use super::Renderer;
use super::codec;

pub(crate) fn sorted_fields(fields: &[Field]) -> Vec<&Field> {
    let mut sorted: Vec<&Field> = fields.iter().collect();
    sorted.sort_by_key(|field| field.id);
    sorted
}

pub(crate) fn deprecated(annotations: &[Annotation]) -> Option<String> {
    annotations.iter().find_map(|annotation| match &annotation.kind {
        AnnotationKind::Deprecated { reason: Some(reason) } => Some(format!("#[deprecated(note = {})]", rust_string(reason))),
        AnnotationKind::Deprecated { reason: None } => Some("#[deprecated]".to_owned()),
        _ => None,
    })
}

pub(crate) fn decl_params(params: &[String]) -> Result<String, String> {
    if params.is_empty() {
        return Ok(String::new());
    }
    let mut rendered = Vec::new();
    for param in params {
        rendered.push(rust_ident(param)?);
    }
    Ok(format!("<{}>", rendered.join(", ")))
}

pub(crate) fn structure(renderer: &mut Renderer<'_>, structure: &Struct) -> Result<(), BuildError> {
    let name =
        rust_ident(&structure.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(structure.name_span.start, reason)))?;
    let params = decl_params(&structure.type_params)
        .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(structure.name_span.start, reason)))?;
    if let Some(attribute) = deprecated(&structure.annotations) {
        renderer.line(attribute);
    }
    renderer.line("#[derive(Debug, Clone, PartialEq)]");
    if structure.fields.is_empty() {
        renderer.line(format!("pub struct {name}{params} {{}}"));
    } else {
        renderer.open(format!("pub struct {name}{params} {{"));
        for field in sorted_fields(&structure.fields) {
            let field_name =
                rust_ident(&field.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(field.name_span.start, reason)))?;
            let ty = renderer.ty(&field.ty, &structure.type_params)?;
            if let Some(attribute) = deprecated(&field.annotations) {
                renderer.line(attribute);
            }
            renderer.line(format!("pub {field_name}: {ty},"));
        }
        renderer.close("}");
    }
    renderer.blank();
    codec::structure(renderer, &name, &structure.type_params, &structure.fields)?;
    renderer.blank();
    Ok(())
}

pub(crate) fn enumeration(renderer: &mut Renderer<'_>, enumeration: &Enum) -> Result<(), BuildError> {
    let name = rust_ident(&enumeration.name)
        .map_err(|reason| BuildError::InvalidIdentifier(renderer.error(enumeration.name_span.start, reason)))?;
    if let Some(attribute) = deprecated(&enumeration.annotations) {
        renderer.line(attribute);
    }
    renderer.line("#[derive(Debug, Clone, Copy, PartialEq, Eq)]");
    renderer.line("#[non_exhaustive]");
    renderer.open(format!("pub enum {name} {{"));
    for variant in &enumeration.variants {
        let variant_name =
            rust_ident(&variant.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(variant.name_span.start, reason)))?;
        if let Some(attribute) = deprecated(&variant.annotations) {
            renderer.line(attribute);
        }
        renderer.line(format!("{variant_name},"));
    }
    renderer.line(format!("Unknown({}),", backing_type(enumeration.backing)));
    renderer.close("}");
    renderer.blank();
    codec::enumeration(renderer, &name, enumeration)?;
    renderer.blank();
    Ok(())
}

pub(crate) fn union_type(renderer: &mut Renderer<'_>, union: &Union) -> Result<(), BuildError> {
    let name = rust_ident(&union.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(union.name_span.start, reason)))?;
    if let Some(attribute) = deprecated(&union.annotations) {
        renderer.line(attribute);
    }
    renderer.line("#[derive(Debug, Clone, PartialEq)]");
    renderer.line("#[non_exhaustive]");
    renderer.open(format!("pub enum {name} {{"));
    for variant in &union.variants {
        let variant_name =
            rust_ident(&variant.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(variant.name_span.start, reason)))?;
        if let Some(attribute) = deprecated(&variant.annotations) {
            renderer.line(attribute);
        }
        if variant.fields.is_empty() {
            renderer.line(format!("{variant_name} {{}},"));
            continue;
        }
        renderer.open(format!("{variant_name} {{"));
        for field in sorted_fields(&variant.fields) {
            let field_name =
                rust_ident(&field.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(field.name_span.start, reason)))?;
            let ty = renderer.ty(&field.ty, &[])?;
            if let Some(attribute) = deprecated(&field.annotations) {
                renderer.line(attribute);
            }
            renderer.line(format!("{field_name}: {ty},"));
        }
        renderer.close("},");
    }
    renderer.line("Unknown { id: u32, payload: apsa::Bytes },");
    renderer.close("}");
    renderer.blank();
    codec::union_type(renderer, &name, union)?;
    renderer.blank();
    Ok(())
}

pub(crate) fn backing_type(backing: Backing) -> &'static str {
    match backing {
        Backing::U8 => "u8",
        Backing::U16 => "u16",
        Backing::U32 => "u32",
    }
}
