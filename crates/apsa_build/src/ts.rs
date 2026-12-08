use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use apsa_idl::{Annotation, AnnotationKind, DefaultValue, Enum, Field, Item, Method, RenameRule, Service, Struct, Ty, Union};

use crate::config::Config;
use crate::error::BuildError;
use crate::graph::Program;
use crate::output::{FileKind, GeneratedFile};
use crate::resolve::Resolved;

const RUNTIME_IMPORTS: &[&str] = &[
    "CallError",
    "CodecError",
    "Reader",
    "Writer",
    "compareValues",
    "readBool",
    "readBytes",
    "readF32",
    "readF64",
    "readI16",
    "readI32",
    "readI64",
    "readI8",
    "readList",
    "readMap",
    "readOption",
    "readString",
    "readTime",
    "readU16",
    "readU32",
    "readU64",
    "readU8",
    "readUuid",
    "writeBool",
    "writeBytes",
    "writeF32",
    "writeF64",
    "writeI16",
    "writeI32",
    "writeI64",
    "writeI8",
    "writeList",
    "writeMap",
    "writeOption",
    "writeString",
    "writeTime",
    "writeU16",
    "writeU32",
    "writeU64",
    "writeU8",
    "writeUuid",
];

const RUNTIME_TYPE_IMPORTS: &[&str] = &["CallOptions", "Transport"];

pub(crate) fn emit(program: &Program, config: &Config) -> Result<Vec<GeneratedFile>, BuildError> {
    let Some(dir) = config.ts_dir.clone() else {
        return Err(BuildError::InvalidConfig { message: "TypeScript output directory is not configured".to_owned() });
    };
    let mut files = Vec::new();
    files.push(GeneratedFile {
        root: dir.clone(),
        path: PathBuf::from("runtime.ts"),
        contents: runtime().to_owned(),
        kind: FileKind::TypeScript,
    });
    let reachable = reachable(program)?;
    for index in 0..program.modules.len() {
        let own: BTreeSet<(usize, String)> = reachable.iter().filter(|(module, _)| *module == index).cloned().collect();
        let has_service =
            program.module(index).is_some_and(|module| module.schema.items.iter().any(|item| matches!(item, Item::Service(_))));
        let name = program.module(index).map_or("module", |module| module.name.as_str());
        let contents = if has_service || !own.is_empty() { module_file(program, index, &own, config)? } else { "export {};\n".to_owned() };
        files.push(GeneratedFile { root: dir.clone(), path: PathBuf::from(format!("{name}.ts")), contents, kind: FileKind::TypeScript });
    }
    Ok(files)
}

struct TsRenderer<'a> {
    program: &'a Program,
    module: usize,
    config: &'a Config,
    out: String,
    indent: usize,
    used_names: BTreeMap<String, (usize, String)>,
    imports: BTreeMap<usize, BTreeSet<String>>,
}

fn module_file(program: &Program, module: usize, reachable: &BTreeSet<(usize, String)>, config: &Config) -> Result<String, BuildError> {
    let Some(source) = program.module(module) else {
        return Err(BuildError::InvalidConfig { message: "generated module is missing from the program".to_owned() });
    };
    let mut renderer =
        TsRenderer { program, module, config, out: String::new(), indent: 0, used_names: BTreeMap::new(), imports: BTreeMap::new() };
    for item in &source.schema.items {
        if let Item::Struct(structure) = item {
            renderer.used_names.insert(structure.name.clone(), (module, structure.name.clone()));
        }
        if let Item::Enum(enumeration) = item {
            renderer.used_names.insert(enumeration.name.clone(), (module, enumeration.name.clone()));
        }
        if let Item::Union(union) = item {
            renderer.used_names.insert(union.name.clone(), (module, union.name.clone()));
        }
    }
    for item in &source.schema.items {
        match item {
            Item::Struct(structure) if reachable.contains(&(module, structure.name.clone())) => renderer.structure(structure)?,
            Item::Enum(enumeration) if reachable.contains(&(module, enumeration.name.clone())) => renderer.enumeration(enumeration)?,
            Item::Union(union) if reachable.contains(&(module, union.name.clone())) => renderer.union_type(union)?,
            Item::Service(service) => renderer.service(service)?,
            Item::Table(_) | Item::Queue(_) | Item::Struct(_) | Item::Enum(_) | Item::Union(_) => {}
        }
    }
    let mut header = String::new();
    header.push_str(&format!("import {{ {} }} from \"./runtime\";\n", RUNTIME_IMPORTS.join(", ")));
    header.push_str(&format!("import type {{ {} }} from \"./runtime\";\n", RUNTIME_TYPE_IMPORTS.join(", ")));
    for (target, symbols) in &renderer.imports {
        let Some(target_module) = program.module(*target) else {
            continue;
        };
        header.push_str(&format!(
            "import {{ {} }} from \"./{}\";\n",
            symbols.iter().cloned().collect::<Vec<_>>().join(", "),
            target_module.name
        ));
    }
    if !header.is_empty() {
        header.push('\n');
    }
    Ok(header + &renderer.out)
}

impl TsRenderer<'_> {
    fn line(&mut self, text: impl AsRef<str>) {
        for _ in 0..self.indent {
            self.out.push_str("    ");
        }
        self.out.push_str(text.as_ref());
        self.out.push('\n');
    }

    fn blank(&mut self) {
        self.out.push('\n');
    }

    fn open(&mut self, text: impl AsRef<str>) {
        self.line(text);
        self.indent += 1;
    }

    fn close(&mut self, text: impl AsRef<str>) {
        self.indent = self.indent.saturating_sub(1);
        self.line(text);
    }

    fn close_open(&mut self, text: impl AsRef<str>) {
        self.indent = self.indent.saturating_sub(1);
        self.line(text);
        self.indent += 1;
    }

    fn doc(&mut self, doc: Option<&String>) {
        let Some(doc) = doc else {
            return;
        };
        self.line("/**");
        for line in doc.lines() {
            self.line(format!(" * {}", line.replace("*/", "*\\/")));
        }
        self.line(" */");
    }

    fn symbol(&mut self, target: usize, name: &str) -> Result<String, BuildError> {
        if target == self.module {
            return Ok(name.to_owned());
        }
        if let Some((existing_module, existing_name)) = self.used_names.get(name) {
            if *existing_module != target || existing_name != name {
                return Err(BuildError::UnsupportedLayout(crate::error::SourceError::new(
                    self.path(),
                    format!("TypeScript type `{name}` from module `{}` collides with another module", self.module_stem(target)),
                )));
            }
            return Ok(name.to_owned());
        }
        self.used_names.insert(name.to_owned(), (target, name.to_owned()));
        self.imports.entry(target).or_default().insert(name.to_owned());
        Ok(name.to_owned())
    }

    fn codec(&mut self, target: usize, name: &str, encode: bool) -> Result<String, BuildError> {
        if target == self.module {
            return Ok(format!("{}{}", if encode { "encode" } else { "decode" }, name));
        }
        let symbol = self.symbol(target, name)?;
        let function = format!("{}{}", if encode { "encode" } else { "decode" }, symbol);
        self.imports.entry(target).or_default().insert(function.clone());
        Ok(function)
    }

    fn module_stem(&self, target: usize) -> &str {
        self.program.module(target).map_or("?", |module| module.name.as_str())
    }

    fn path(&self) -> &std::path::Path {
        self.program.module(self.module).map_or_else(|| std::path::Path::new("?"), |module| module.path.as_path())
    }

    fn render_ty(&mut self, ty: &Ty, params: &[String], _rename: Option<RenameRule>) -> Result<String, BuildError> {
        Ok(match ty {
            Ty::Bool => "boolean".to_owned(),
            Ty::U8 | Ty::U16 | Ty::U32 | Ty::I8 | Ty::I16 | Ty::I32 | Ty::F32 | Ty::F64 | Ty::Time => "number".to_owned(),
            Ty::U64 | Ty::I64 => "bigint".to_owned(),
            Ty::Uuid => "string".to_owned(),
            Ty::Bytes => "Uint8Array".to_owned(),
            Ty::Str { .. } => "string".to_owned(),
            Ty::List(item) | Ty::Vec { item, .. } => format!("Array<{}>", self.render_ty(item, params, _rename)?),
            Ty::Map { key, value } => {
                format!("Map<{}, {}>", self.render_ty(key, params, _rename)?, self.render_ty(value, params, _rename)?)
            }
            Ty::Optional { inner, .. } => format!("{} | null", self.render_ty(inner, params, _rename)?),
            Ty::Named { name, args, .. } => match self.program.resolve(self.module, name, params) {
                Some(Resolved::Param) => name.clone(),
                Some(Resolved::Item { module, item }) => {
                    let symbol = self.symbol(module, item.name())?;
                    if args.is_empty() {
                        symbol
                    } else {
                        let mut rendered = Vec::new();
                        for arg in args {
                            rendered.push(self.render_ty(arg, params, _rename)?);
                        }
                        format!("{symbol}<{}>", rendered.join(", "))
                    }
                }
                None => {
                    return Err(BuildError::UnresolvedType(crate::error::SourceError::new(self.path(), format!("`{name}` is unresolved"))));
                }
            },
        })
    }

    fn structure(&mut self, structure: &Struct) -> Result<(), BuildError> {
        let rename = rename_rule(&structure.annotations).or(self.config.ts_rename);
        self.doc(structure.doc.as_ref());
        if structure.type_params.is_empty() {
            self.open(format!("export interface {} {{", structure.name));
        } else {
            self.open(format!("export interface {}<{}> {{", structure.name, structure.type_params.join(", ")));
        }
        for field in sorted_fields(&structure.fields) {
            self.doc(field.doc.as_ref());
            let name = property_name(&field.name, rename);
            let ty = self.render_ty(&field.ty, &structure.type_params, rename)?;
            self.line(format!("{name}: {ty};"));
        }
        self.close("}");
        self.blank();

        let mut encoder_params = String::new();
        for param in &structure.type_params {
            encoder_params.push_str(&format!(", encode{param}: (value: {param}, w: Writer) => void"));
        }
        self.open(format!(
            "export function encode{}{}(value: {}{}, w: Writer{}): void {{",
            structure.name,
            params_decl(&structure.type_params),
            structure.name,
            params_decl(&structure.type_params),
            encoder_params
        ));
        let fields = sorted_fields(&structure.fields);
        let optionals = optional_bits(&fields);
        if optionals.is_empty() {
            self.line("const mask = 0n;");
        } else {
            self.line("let mask = 0n;");
            for (bit, field) in &optionals {
                let access = access_property("value", &field.name, rename);
                self.line(format!("if ({access} !== null) {{ mask |= 1n << {}n; }}", bit));
            }
        }
        self.open("w.frame(mask, (w) => {");
        for field in &fields {
            let mut access = access_property("value", &field.name, rename);
            let ty = strip_optional(&field.ty);
            if matches!(field.ty, Ty::Optional { .. }) {
                access.push('!');
            }
            self.encode_value(ty, &access, &structure.type_params, rename)?;
        }
        self.close("});");
        self.close("}");
        self.blank();

        let mut decoder_params = String::new();
        for param in &structure.type_params {
            decoder_params.push_str(&format!(", decode{param}: (r: Reader) => {param}"));
        }
        self.open(format!(
            "export function decode{}{}(r: Reader{}): {}{} {{",
            structure.name,
            params_decl(&structure.type_params),
            decoder_params,
            structure.name,
            params_decl(&structure.type_params)
        ));
        if fields.is_empty() {
            self.line("r.frame();");
            self.line(format!("return {{}} as {}{};", structure.name, params_decl(&structure.type_params)));
        } else {
            if optionals.is_empty() {
                self.line("const body = r.frame().body;");
            } else {
                self.line("const { body, mask } = r.frame();");
            }
            self.line(format!("const value = {{}} as {}{};", structure.name, params_decl(&structure.type_params)));
            for field in &fields {
                let expression = if let Some((bit, _)) = optionals.iter().find(|(_, optional)| optional.id == field.id) {
                    let decoded = self.decode_value(strip_optional(&field.ty), "body", &structure.type_params, rename)?;
                    format!("(mask & (1n << {bit}n)) !== 0n ? {decoded} : null")
                } else if field.default.is_some() {
                    let decoded = self.decode_value(&field.ty, "body", &structure.type_params, rename)?;
                    format!("body.isEmpty() ? {} : {decoded}", self.default_value(field, rename)?)
                } else {
                    self.decode_value(&field.ty, "body", &structure.type_params, rename)?
                };
                self.line(format!("{} = {expression};", access_property("value", &field.name, rename)));
            }
            self.line("return value;");
        }
        self.close("}");
        self.blank();
        Ok(())
    }

    fn enumeration(&mut self, enumeration: &Enum) -> Result<(), BuildError> {
        self.doc(enumeration.doc.as_ref());
        self.open(format!("export const {} = {{", enumeration.name));
        for variant in &enumeration.variants {
            self.doc(variant.doc.as_ref());
            self.line(format!("{}: {},", variant.name, variant.value));
        }
        self.close("} as const;");
        self.blank();
        self.line(format!(
            "export type {} = (typeof {})[keyof typeof {}] | (number & {{}});",
            enumeration.name, enumeration.name, enumeration.name
        ));
        self.blank();
        self.open(format!("export function encode{}(value: {}, w: Writer): void {{", enumeration.name, enumeration.name));
        self.line("w.varint(BigInt(value) << 1n);");
        self.close("}");
        self.blank();
        self.open(format!("export function decode{}(r: Reader): {} {{", enumeration.name, enumeration.name));
        self.line("const [tag, present] = r.tag();");
        self.line("if (present) { r.skipFrame(); }");
        self.line(format!("return tag as {};", enumeration.name));
        self.close("}");
        self.blank();
        Ok(())
    }

    fn union_type(&mut self, union: &Union) -> Result<(), BuildError> {
        let rename = rename_rule(&union.annotations).or(self.config.ts_rename);
        self.doc(union.doc.as_ref());
        self.open(format!("export type {} =", union.name));
        for variant in &union.variants {
            self.doc(variant.doc.as_ref());
            let shape = self.variant_shape(variant, rename, true)?;
            self.line(format!("| {{ kind: {}; value: {} }}", variant.id, shape));
        }
        self.line("| { kind: number; unknown: Uint8Array };");
        self.close("");
        self.blank();

        self.open(format!("export function encode{}(value: {}, w: Writer): void {{", union.name, union.name));
        self.open("switch (value.kind) {");
        for variant in &union.variants {
            self.open(format!("case {}: {{", variant.id));
            let shape = self.variant_shape(variant, rename, true)?;
            self.line(format!("const variant = value as {{ kind: {}; value: {} }};", variant.id, shape));
            self.line(format!("w.tag({}, true);", variant.id));
            let fields = sorted_fields(&variant.fields);
            let optionals = optional_bits(&fields);
            if optionals.is_empty() {
                self.line("const mask = 0n;");
            } else {
                self.line("let mask = 0n;");
                for (bit, field) in &optionals {
                    self.line(format!(
                        "if ({}.{} !== null) {{ mask |= 1n << {}n; }}",
                        "variant.value",
                        property_name(&field.name, rename),
                        bit
                    ));
                }
            }
            self.open("w.frame(mask, (w) => {");
            for field in &fields {
                let mut access = access_property("variant.value", &field.name, rename);
                let ty = strip_optional(&field.ty);
                if matches!(field.ty, Ty::Optional { .. }) {
                    access.push('!');
                }
                self.encode_value(ty, &access, &[], rename)?;
            }
            self.close("});");
            self.line("break;");
            self.close("}");
        }
        self.open("default: {");
        self.line("const unknown = value as { kind: number; unknown: Uint8Array };");
        self.line("w.tag(unknown.kind, unknown.unknown.length > 0);");
        self.line("w.bytes(unknown.unknown);");
        self.line("break;");
        self.close("}");
        self.close("}");
        self.close("}");
        self.blank();

        self.open(format!("export function decode{}(r: Reader): {} {{", union.name, union.name));
        self.line("const [tag, present] = r.tag();");
        self.open("switch (tag) {");
        for variant in &union.variants {
            self.open(format!("case {}: {{", variant.id));
            self.line("if (!present) { throw new CodecError(\"missing union payload\"); }");
            let fields = sorted_fields(&variant.fields);
            let optionals = optional_bits(&fields);
            if optionals.is_empty() {
                self.line("const body = r.frame().body;");
            } else {
                self.line("const { body, mask } = r.frame();");
            }
            if fields.is_empty() {
                self.line(format!("return {{ kind: {}, value: {{}} }};", variant.id));
            } else {
                let shape = self.variant_shape(variant, rename, true)?;
                self.line(format!("const value = {{}} as {shape};"));
                for field in &fields {
                    let expression = if let Some((bit, _)) = optionals.iter().find(|(_, optional)| optional.id == field.id) {
                        let decoded = self.decode_value(strip_optional(&field.ty), "body", &[], rename)?;
                        format!("(mask & (1n << {bit}n)) !== 0n ? {decoded} : null")
                    } else if field.default.is_some() {
                        let decoded = self.decode_value(&field.ty, "body", &[], rename)?;
                        format!("body.isEmpty() ? {} : {decoded}", self.default_value(field, rename)?)
                    } else {
                        self.decode_value(&field.ty, "body", &[], rename)?
                    };
                    self.line(format!("{} = {expression};", access_property("value", &field.name, rename)));
                }
                self.line(format!("return {{ kind: {}, value }};", variant.id));
            }
            self.close("}");
        }
        self.open("default: {");
        self.open("if (present) {");
        self.line("const start = r.position();");
        self.line("r.skipFrame();");
        self.line("return { kind: tag, unknown: r.slice(start, r.position()) };");
        self.close("}");
        self.line("return { kind: tag, unknown: new Uint8Array(0) };");
        self.close("}");
        self.close("}");
        self.close("}");
        self.blank();
        Ok(())
    }

    fn variant_shape(
        &mut self,
        variant: &apsa_idl::UnionVariant,
        rename: Option<RenameRule>,
        _declaration: bool,
    ) -> Result<String, BuildError> {
        if variant.fields.is_empty() {
            return Ok("{}".to_owned());
        }
        let mut parts = Vec::new();
        for field in sorted_fields(&variant.fields) {
            let property = property_name(&field.name, rename);
            let ty = self.render_ty(&field.ty, &[], rename)?;
            parts.push(format!("{property}: {ty}"));
        }
        Ok(format!("{{ {} }}", parts.join("; ")))
    }

    fn service(&mut self, service: &Service) -> Result<(), BuildError> {
        let constant = format!("{}_SERVICE", crate::naming::upper_snake(&service.name));
        let namespace = self.program.module(self.module).map_or("", |module| module.schema.namespace.as_str());
        self.doc(service.doc.as_ref());
        self.line(format!("export const {constant} = \"{namespace}.{}\";", service.name));
        self.blank();
        for method in &service.methods {
            self.client_method(service, method, &constant)?;
            self.blank();
        }
        self.line(format!("export const {} = {{", lower_camel(&service.name)));
        for method in &service.methods {
            self.line(format!("    {}: {},", lower_camel(&method.name), client_name(service, method)));
        }
        self.line("} as const;");
        self.blank();
        Ok(())
    }

    fn client_method(&mut self, service: &Service, method: &Method, constant: &str) -> Result<(), BuildError> {
        let namespace = self.program.module(self.module).map_or("", |module| module.schema.namespace.as_str()).to_owned();
        let input = self.render_ty(&method.input, &[], None)?;
        let output = self.render_ty(&method.output, &[], None)?;
        let name = client_name(service, method);
        self.doc(method.doc.as_ref());
        self.open(format!(
            "export async function {name}(transport: Transport, request: {input}, options?: CallOptions): Promise<{output}> {{"
        ));
        self.line("const w = new Writer();");
        self.encode_value(&method.input, "request", &[], None)?;
        self.open("const response = await transport({");
        self.line(format!("service: {constant},"));
        self.line(format!("method: {},", crate::naming::rust_string(&method.name)));
        self.line("requestId: options?.requestId ?? null,");
        self.line("timeoutMs: options?.timeoutMs ?? null,");
        self.line("headers: options?.headers ?? {},");
        self.line("body: w.finish(),");
        self.close("}, { signal: options?.signal });");
        if let Some(throws) = &method.throws {
            let throws_ty = self.render_ty(throws, &[], None)?;
            let throws_name = match throws {
                Ty::Named { name, .. } => name.rsplit('.').next().unwrap_or(name).to_owned(),
                other => other.to_string(),
            };
            let decode = self.decode_value(throws, "new Reader(error.detailPayload)", &[], None)?;
            self.open("if (response.error !== null) {");
            self.line("const error = response.error;");
            self.open("if (");
            self.line("error.detailType !== null");
            self.line(format!("&& (error.detailType === \"{namespace}.{throws_name}\" || error.detailType.endsWith(\"::{throws_name}\"))"));
            self.line("&& error.detailPayload !== null");
            self.close_open(") {");
            self.line(format!("throw CallError.domain<{throws_ty}>({decode});"));
            self.close("}");
            self.line(format!("throw CallError.rpc<{throws_ty}>(error);"));
            self.close("}");
        } else {
            self.line("if (response.error !== null) { throw response.error; }");
        }
        self.line("const reader = new Reader(response.body);");
        let decoded = self.decode_value(&method.output, "reader", &[], None)?;
        self.line(format!("return {decoded};"));
        self.close("}");
        Ok(())
    }

    fn encode_value(&mut self, ty: &Ty, expression: &str, params: &[String], rename: Option<RenameRule>) -> Result<(), BuildError> {
        match ty {
            Ty::Bool => self.line(format!("writeBool({expression}, w);")),
            Ty::U8 => self.line(format!("writeU8({expression}, w);")),
            Ty::U16 => self.line(format!("writeU16({expression}, w);")),
            Ty::U32 => self.line(format!("writeU32({expression}, w);")),
            Ty::U64 => self.line(format!("writeU64({expression}, w);")),
            Ty::I8 => self.line(format!("writeI8({expression}, w);")),
            Ty::I16 => self.line(format!("writeI16({expression}, w);")),
            Ty::I32 => self.line(format!("writeI32({expression}, w);")),
            Ty::I64 => self.line(format!("writeI64({expression}, w);")),
            Ty::F32 => self.line(format!("writeF32({expression}, w);")),
            Ty::F64 => self.line(format!("writeF64({expression}, w);")),
            Ty::Uuid => self.line(format!("writeUuid({expression}, w);")),
            Ty::Time => self.line(format!("writeTime({expression}, w);")),
            Ty::Bytes => self.line(format!("writeBytes({expression}, w);")),
            Ty::Str { .. } => self.line(format!("writeString({expression}, w);")),
            Ty::List(item) | Ty::Vec { item, .. } => {
                let encoder = self.encoder(item, params, rename)?;
                self.line(format!("writeList({expression}, w, {encoder});"));
            }
            Ty::Map { key, value } => {
                let key = self.encoder(key, params, rename)?;
                let value = self.encoder(value, params, rename)?;
                self.line(format!("writeMap({expression}, w, {key}, {value});"));
            }
            Ty::Optional { inner, .. } => {
                let encoder = self.encoder(inner, params, rename)?;
                self.line(format!("writeOption({expression}, w, {encoder});"));
            }
            Ty::Named { name, args, .. } => match self.program.resolve(self.module, name, params) {
                Some(Resolved::Item { module, item }) => {
                    let function = self.codec(module, item.name(), true)?;
                    let extra = self.generic_encoders(item, args, params, rename)?;
                    self.line(format!("{function}({expression}, w{extra});"));
                }
                Some(Resolved::Param) => self.line(format!("encode{name}({expression}, w);")),
                None => {
                    return Err(BuildError::UnresolvedType(crate::error::SourceError::new(self.path(), format!("`{name}` is unresolved"))));
                }
            },
        }
        Ok(())
    }

    fn encoder(&mut self, ty: &Ty, params: &[String], rename: Option<RenameRule>) -> Result<String, BuildError> {
        Ok(match ty {
            Ty::Bool => "writeBool".to_owned(),
            Ty::U8 => "writeU8".to_owned(),
            Ty::U16 => "writeU16".to_owned(),
            Ty::U32 => "writeU32".to_owned(),
            Ty::U64 => "writeU64".to_owned(),
            Ty::I8 => "writeI8".to_owned(),
            Ty::I16 => "writeI16".to_owned(),
            Ty::I32 => "writeI32".to_owned(),
            Ty::I64 => "writeI64".to_owned(),
            Ty::F32 => "writeF32".to_owned(),
            Ty::F64 => "writeF64".to_owned(),
            Ty::Uuid => "writeUuid".to_owned(),
            Ty::Time => "writeTime".to_owned(),
            Ty::Bytes => "writeBytes".to_owned(),
            Ty::Str { .. } => "writeString".to_owned(),
            Ty::List(item) | Ty::Vec { item, .. } => format!("(value, w) => writeList(value, w, {})", self.encoder(item, params, rename)?),
            Ty::Map { key, value } => {
                format!(
                    "(value, w) => writeMap(value, w, {}, {})",
                    self.encoder(key, params, rename)?,
                    self.encoder(value, params, rename)?
                )
            }
            Ty::Optional { inner, .. } => format!("(value, w) => writeOption(value, w, {})", self.encoder(inner, params, rename)?),
            Ty::Named { name, args, .. } => match self.program.resolve(self.module, name, params) {
                Some(Resolved::Item { module, item }) => {
                    let function = self.codec(module, item.name(), true)?;
                    let extra = self.generic_encoders(item, args, params, rename)?;
                    if extra.is_empty() { function } else { format!("(value, w) => {function}(value, w{extra})") }
                }
                Some(Resolved::Param) => format!("encode{name}"),
                None => {
                    return Err(BuildError::UnresolvedType(crate::error::SourceError::new(self.path(), format!("`{name}` is unresolved"))));
                }
            },
        })
    }

    fn decode_value(&mut self, ty: &Ty, reader: &str, params: &[String], rename: Option<RenameRule>) -> Result<String, BuildError> {
        Ok(match ty {
            Ty::Bool => format!("readBool({reader})"),
            Ty::U8 => format!("readU8({reader})"),
            Ty::U16 => format!("readU16({reader})"),
            Ty::U32 => format!("readU32({reader})"),
            Ty::U64 => format!("readU64({reader})"),
            Ty::I8 => format!("readI8({reader})"),
            Ty::I16 => format!("readI16({reader})"),
            Ty::I32 => format!("readI32({reader})"),
            Ty::I64 => format!("readI64({reader})"),
            Ty::F32 => format!("readF32({reader})"),
            Ty::F64 => format!("readF64({reader})"),
            Ty::Uuid => format!("readUuid({reader})"),
            Ty::Time => format!("readTime({reader})"),
            Ty::Bytes => format!("readBytes({reader})"),
            Ty::Str { .. } => format!("readString({reader})"),
            Ty::List(item) | Ty::Vec { item, .. } => format!("readList({reader}, {})", self.decoder(item, params, rename)?),
            Ty::Map { key, value } => {
                format!("readMap({reader}, {}, {})", self.decoder(key, params, rename)?, self.decoder(value, params, rename)?)
            }
            Ty::Optional { inner, .. } => format!("readOption({reader}, {})", self.decoder(inner, params, rename)?),
            Ty::Named { name, args, .. } => match self.program.resolve(self.module, name, params) {
                Some(Resolved::Item { module, item }) => {
                    let function = self.codec(module, item.name(), false)?;
                    let extra = self.generic_decoders(item, args, params, rename)?;
                    format!("{function}({reader}{extra})")
                }
                Some(Resolved::Param) => format!("decode{name}({reader})"),
                None => {
                    return Err(BuildError::UnresolvedType(crate::error::SourceError::new(self.path(), format!("`{name}` is unresolved"))));
                }
            },
        })
    }

    fn decoder(&mut self, ty: &Ty, params: &[String], rename: Option<RenameRule>) -> Result<String, BuildError> {
        Ok(match ty {
            Ty::Bool => "readBool".to_owned(),
            Ty::U8 => "readU8".to_owned(),
            Ty::U16 => "readU16".to_owned(),
            Ty::U32 => "readU32".to_owned(),
            Ty::U64 => "readU64".to_owned(),
            Ty::I8 => "readI8".to_owned(),
            Ty::I16 => "readI16".to_owned(),
            Ty::I32 => "readI32".to_owned(),
            Ty::I64 => "readI64".to_owned(),
            Ty::F32 => "readF32".to_owned(),
            Ty::F64 => "readF64".to_owned(),
            Ty::Uuid => "readUuid".to_owned(),
            Ty::Time => "readTime".to_owned(),
            Ty::Bytes => "readBytes".to_owned(),
            Ty::Str { .. } => "readString".to_owned(),
            Ty::List(item) | Ty::Vec { item, .. } => format!("(r) => readList(r, {})", self.decoder(item, params, rename)?),
            Ty::Map { key, value } => {
                format!("(r) => readMap(r, {}, {})", self.decoder(key, params, rename)?, self.decoder(value, params, rename)?)
            }
            Ty::Optional { inner, .. } => format!("(r) => readOption(r, {})", self.decoder(inner, params, rename)?),
            Ty::Named { name, args, .. } => match self.program.resolve(self.module, name, params) {
                Some(Resolved::Item { module, item }) => {
                    let function = self.codec(module, item.name(), false)?;
                    let extra = self.generic_decoders(item, args, params, rename)?;
                    if extra.is_empty() { function } else { format!("(r) => {function}(r{extra})") }
                }
                Some(Resolved::Param) => format!("decode{name}"),
                None => {
                    return Err(BuildError::UnresolvedType(crate::error::SourceError::new(self.path(), format!("`{name}` is unresolved"))));
                }
            },
        })
    }

    fn generic_encoders(&mut self, item: &Item, args: &[Ty], params: &[String], rename: Option<RenameRule>) -> Result<String, BuildError> {
        let Item::Struct(structure) = item else {
            return Ok(String::new());
        };
        let mut out = String::new();
        for (param, arg) in structure.type_params.iter().zip(args) {
            let _ = param;
            let encoder = self.encoder(arg, params, rename)?;
            out.push_str(&format!(", {encoder}"));
        }
        Ok(out)
    }

    fn generic_decoders(&mut self, item: &Item, args: &[Ty], params: &[String], rename: Option<RenameRule>) -> Result<String, BuildError> {
        let Item::Struct(structure) = item else {
            return Ok(String::new());
        };
        let mut out = String::new();
        for (param, arg) in structure.type_params.iter().zip(args) {
            let _ = param;
            let decoder = self.decoder(arg, params, rename)?;
            out.push_str(&format!(", {decoder}"));
        }
        Ok(out)
    }

    fn default_value(&mut self, field: &Field, rename: Option<RenameRule>) -> Result<String, BuildError> {
        let ty = match &field.ty {
            Ty::Optional { inner, .. } => inner.as_ref(),
            other => other,
        };
        let Some(default) = &field.default else {
            return Ok("undefined as never".to_owned());
        };
        match default {
            DefaultValue::Bool(value) => Ok(value.to_string()),
            DefaultValue::Integer(value) => Ok(match ty {
                Ty::U64 | Ty::I64 => format!("{value}n"),
                _ => value.to_string(),
            }),
            DefaultValue::Float(value) => Ok(format!("{value:?}")),
            DefaultValue::String(value) => Ok(serde_json::to_string(value).unwrap_or_else(|_| "\"\"".to_owned())),
            DefaultValue::Enum(path) => {
                let Some((enumeration, variant)) = path.rsplit_once('.') else {
                    return Ok("undefined as never".to_owned());
                };
                let symbol = match self.program.resolve(self.module, enumeration, &[]) {
                    Some(Resolved::Item { module, item }) => self.symbol(module, item.name())?,
                    _ => return Ok("undefined as never".to_owned()),
                };
                let _ = rename;
                Ok(format!("{symbol}.{variant}"))
            }
            DefaultValue::Default => Ok(match ty {
                Ty::Bool => "false".to_owned(),
                Ty::U64 | Ty::I64 => "0n".to_owned(),
                Ty::Str { .. } => "\"\"".to_owned(),
                Ty::Bytes => "new Uint8Array(0)".to_owned(),
                Ty::U8 | Ty::U16 | Ty::U32 | Ty::I8 | Ty::I16 | Ty::I32 | Ty::F32 | Ty::F64 | Ty::Time => "0".to_owned(),
                Ty::List(_) | Ty::Vec { .. } => "[]".to_owned(),
                Ty::Map { .. } => "new Map()".to_owned(),
                Ty::Optional { .. } => "null".to_owned(),
                Ty::Named { .. } | Ty::Uuid => "undefined as never".to_owned(),
            }),
        }
    }
}

fn strip_optional(ty: &Ty) -> &Ty {
    match ty {
        Ty::Optional { inner, .. } => inner,
        other => other,
    }
}

fn lower_camel(name: &str) -> String {
    let mut words = words(name).into_iter();
    let mut out = words.next().unwrap_or_default();
    for word in words {
        out.push_str(&capitalize(&word));
    }
    out
}

fn client_name(service: &Service, method: &Method) -> String {
    format!("{}{}", lower_camel(&service.name), capitalize(&method.name))
}

fn sorted_fields(fields: &[Field]) -> Vec<&Field> {
    let mut sorted: Vec<&Field> = fields.iter().collect();
    sorted.sort_by_key(|field| field.id);
    sorted
}

fn optional_bits<'a>(fields: &[&'a Field]) -> Vec<(usize, &'a Field)> {
    fields.iter().filter(|field| field.ty.is_optional()).enumerate().map(|(bit, field)| (bit, *field)).collect()
}

fn params_decl(params: &[String]) -> String {
    if params.is_empty() { String::new() } else { format!("<{}>", params.join(", ")) }
}

fn rename_rule(annotations: &[Annotation]) -> Option<RenameRule> {
    annotations.iter().find_map(|annotation| match annotation.kind {
        AnnotationKind::RenameAll { rule } => Some(rule),
        _ => None,
    })
}

fn property_name(name: &str, rename: Option<RenameRule>) -> String {
    let renamed = match rename {
        Some(rule) => apply_rename(name, rule),
        None => name.to_owned(),
    };
    if is_identifier(&renamed) { renamed } else { format!("\"{renamed}\"") }
}

fn access_property(base: &str, name: &str, rename: Option<RenameRule>) -> String {
    let property = property_name(name, rename);
    if property.starts_with('"') { format!("{base}[{property}]") } else { format!("{base}.{property}") }
}

fn is_identifier(name: &str) -> bool {
    let mut characters = name.chars();
    characters.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_' || first == '$')
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_' || character == '$')
}

fn apply_rename(name: &str, rule: RenameRule) -> String {
    let words = words(name);
    match rule {
        RenameRule::CamelCase => {
            let mut iter = words.iter();
            let mut out = iter.next().cloned().unwrap_or_default();
            for word in iter {
                out.push_str(&capitalize(word));
            }
            out
        }
        RenameRule::PascalCase => words.iter().map(|word| capitalize(word)).collect(),
        RenameRule::SnakeCase => words.join("_"),
        RenameRule::ScreamingSnakeCase => words.join("_").to_ascii_uppercase(),
        RenameRule::KebabCase => words.join("-"),
    }
}

fn capitalize(word: &str) -> String {
    let mut characters = word.chars();
    let Some(first) = characters.next() else {
        return String::new();
    };
    first.to_ascii_uppercase().to_string() + characters.as_str()
}

fn words(name: &str) -> Vec<String> {
    let characters: Vec<char> = name.chars().collect();
    let mut words = Vec::new();
    let mut current = String::new();
    for (index, character) in characters.iter().enumerate() {
        if *character == '_' || *character == '-' {
            if !current.is_empty() {
                words.push(current.to_ascii_lowercase());
                current.clear();
            }
            continue;
        }
        if character.is_uppercase() && !current.is_empty() {
            let previous = characters.get(index.saturating_sub(1)).copied();
            let next = characters.get(index + 1).copied();
            let boundary = previous.is_some_and(|previous| previous.is_lowercase() || previous.is_ascii_digit())
                || next.is_some_and(|next| next.is_lowercase());
            if boundary {
                words.push(current.to_ascii_lowercase());
                current.clear();
            }
        }
        current.push(*character);
    }
    if !current.is_empty() {
        words.push(current.to_ascii_lowercase());
    }
    words
}

fn reachable(program: &Program) -> Result<BTreeSet<(usize, String)>, BuildError> {
    let mut reachable = BTreeSet::new();
    for module in 0..program.modules.len() {
        let Some(source) = program.module(module) else {
            continue;
        };
        for item in &source.schema.items {
            if let Item::Service(service) = item {
                for method in &service.methods {
                    collect(program, module, &method.input, &[], &mut reachable)?;
                    collect(program, module, &method.output, &[], &mut reachable)?;
                    if let Some(throws) = &method.throws {
                        collect(program, module, throws, &[], &mut reachable)?;
                    }
                }
            }
        }
    }
    Ok(reachable)
}

fn collect(
    program: &Program,
    module: usize,
    ty: &Ty,
    params: &[String],
    reachable: &mut BTreeSet<(usize, String)>,
) -> Result<(), BuildError> {
    match ty {
        Ty::Named { name, args, .. } => {
            for arg in args {
                collect(program, module, arg, params, reachable)?;
            }
            match program.resolve(module, name, params) {
                Some(Resolved::Param) => {}
                Some(Resolved::Item { module: target, item }) => {
                    if !reachable.insert((target, item.name().to_owned())) {
                        return Ok(());
                    }
                    match item {
                        Item::Struct(structure) => {
                            for field in &structure.fields {
                                collect(program, target, &field.ty, &structure.type_params, reachable)?;
                            }
                        }
                        Item::Union(union) => {
                            for variant in &union.variants {
                                for field in &variant.fields {
                                    collect(program, target, &field.ty, &[], reachable)?;
                                }
                            }
                        }
                        Item::Enum(_) | Item::Table(_) | Item::Queue(_) | Item::Service(_) => {}
                    }
                }
                None => {
                    let path = program.module(module).map_or_else(|| std::path::PathBuf::from("?"), |module| module.path.clone());
                    return Err(BuildError::UnresolvedType(crate::error::SourceError::new(
                        path,
                        format!("`{name}` is unresolved for TypeScript"),
                    )));
                }
            }
        }
        Ty::Optional { inner, .. } | Ty::List(inner) => collect(program, module, inner, params, reachable)?,
        Ty::Vec { item, .. } => collect(program, module, item, params, reachable)?,
        Ty::Map { key, value } => {
            collect(program, module, key, params, reachable)?;
            collect(program, module, value, params, reachable)?;
        }
        _ => {}
    }
    Ok(())
}

fn runtime() -> &'static str {
    RUNTIME
}

const RUNTIME: &str = r#"export class CodecError extends Error {}

export class Writer {
    private readonly buffer: number[] = [];

    byte(value: number): void {
        this.buffer.push(value & 0xff);
    }

    bytes(value: Uint8Array): void {
        for (const byte of value) {
            this.buffer.push(byte);
        }
    }

    varint(value: bigint): void {
        let remaining = BigInt.asUintN(64, value);
        while (remaining >= 0x80n) {
            this.buffer.push(Number(remaining & 0x7fn) | 0x80);
            remaining >>= 7n;
        }
        this.buffer.push(Number(remaining));
    }

    zigzag(value: bigint): void {
        this.varint((value << 1n) ^ (value >> 63n));
    }

    tag(index: number, present: boolean): void {
        this.varint((BigInt(index) << 1n) | (present ? 1n : 0n));
    }

    frame(mask: bigint, body: (w: Writer) => void): void {
        const start = this.buffer.length;
        this.buffer.push(0);
        if (mask !== 0n) {
            this.varint(mask);
        }
        body(this);
        const length = BigInt(this.buffer.length - start - 1);
        const header = (length << 1n) | (mask !== 0n ? 1n : 0n);
        this.buffer.splice(start, 1, ...encodeVarint(header));
    }

    finish(): Uint8Array {
        return new Uint8Array(this.buffer);
    }
}

export function encodeVarint(value: bigint): number[] {
    let remaining = BigInt.asUintN(64, value);
    const out: number[] = [];
    while (remaining >= 0x80n) {
        out.push(Number(remaining & 0x7fn) | 0x80);
        remaining >>= 7n;
    }
    out.push(Number(remaining));
    return out;
}

export function varintLen(value: bigint): number {
    return encodeVarint(value).length;
}

export class Reader {
    private offset = 0;

    constructor(private readonly buffer: Uint8Array) {}

    isEmpty(): boolean {
        return this.offset >= this.buffer.length;
    }

    position(): number {
        return this.offset;
    }

    slice(start: number, end: number): Uint8Array {
        return this.buffer.slice(start, end);
    }

    byte(): number {
        if (this.offset >= this.buffer.length) {
            throw new CodecError("unexpected end of input");
        }
        return this.buffer[this.offset++];
    }

    bytes(length: number): Uint8Array {
        if (this.offset + length > this.buffer.length) {
            throw new CodecError("length exceeds remaining input");
        }
        const value = this.buffer.slice(this.offset, this.offset + length);
        this.offset += length;
        return value;
    }

    varint(): bigint {
        let value = 0n;
        let shift = 0n;
        for (;;) {
            const byte = this.byte();
            value |= BigInt(byte & 0x7f) << shift;
            if ((byte & 0x80) === 0) {
                return BigInt.asUintN(64, value);
            }
            shift += 7n;
        }
    }

    zigzag(): bigint {
        const raw = this.varint();
        return BigInt.asIntN(64, (raw >> 1n) ^ -(raw & 1n));
    }

    tag(): [number, boolean] {
        const raw = this.varint();
        return [Number(raw >> 1n), (raw & 1n) === 1n];
    }

    frame(): { body: Reader; mask: bigint } {
        const header = this.varint();
        const length = Number(header >> 1n);
        const body = new Reader(this.bytes(length));
        const mask = (header & 1n) === 1n ? body.varint() : 0n;
        return { body, mask };
    }

    skipFrame(): void {
        this.frame();
    }
}

export function compareValues(left: any, right: any): number {
    if (left === right) {
        return 0;
    }
    return left < right ? -1 : 1;
}

export function writeBool(value: boolean, w: Writer): void {
    w.byte(value ? 1 : 0);
}

export function readBool(r: Reader): boolean {
    const byte = r.byte();
    if (byte === 0) {
        return false;
    }
    if (byte === 1) {
        return true;
    }
    throw new CodecError("invalid bool");
}

export function writeU8(value: number, w: Writer): void {
    w.byte(value);
}

export function readU8(r: Reader): number {
    return r.byte();
}

export function writeI8(value: number, w: Writer): void {
    w.byte(value & 0xff);
}

export function readI8(r: Reader): number {
    return (r.byte() << 24) >> 24;
}

export function writeU16(value: number, w: Writer): void {
    w.varint(BigInt(value));
}

export function readU16(r: Reader): number {
    return Number(r.varint());
}

export function writeU32(value: number, w: Writer): void {
    w.varint(BigInt(value));
}

export function readU32(r: Reader): number {
    return Number(r.varint());
}

export function writeU64(value: bigint, w: Writer): void {
    w.varint(value);
}

export function readU64(r: Reader): bigint {
    return r.varint();
}

export function writeI16(value: number, w: Writer): void {
    w.zigzag(BigInt(value));
}

export function readI16(r: Reader): number {
    return Number(r.zigzag());
}

export function writeI32(value: number, w: Writer): void {
    w.zigzag(BigInt(value));
}

export function readI32(r: Reader): number {
    return Number(r.zigzag());
}

export function writeI64(value: bigint, w: Writer): void {
    w.zigzag(value);
}

export function readI64(r: Reader): bigint {
    return r.zigzag();
}

export function writeF32(value: number, w: Writer): void {
    const bytes = new Uint8Array(4);
    new DataView(bytes.buffer).setFloat32(0, value, true);
    w.bytes(bytes);
}

export function readF32(r: Reader): number {
    const bytes = r.bytes(4);
    return new DataView(bytes.buffer, bytes.byteOffset, 4).getFloat32(0, true);
}

export function writeF64(value: number, w: Writer): void {
    const bytes = new Uint8Array(8);
    new DataView(bytes.buffer).setFloat64(0, value, true);
    w.bytes(bytes);
}

export function readF64(r: Reader): number {
    const bytes = r.bytes(8);
    return new DataView(bytes.buffer, bytes.byteOffset, 8).getFloat64(0, true);
}

export function writeString(value: string, w: Writer): void {
    const bytes = new TextEncoder().encode(value);
    w.varint(BigInt(bytes.length));
    w.bytes(bytes);
}

export function readString(r: Reader): string {
    const length = Number(r.varint());
    return new TextDecoder().decode(r.bytes(length));
}

export function writeBytes(value: Uint8Array, w: Writer): void {
    w.varint(BigInt(value.length));
    w.bytes(value);
}

export function readBytes(r: Reader): Uint8Array {
    const length = Number(r.varint());
    return r.bytes(length);
}

export function writeUuid(value: string, w: Writer): void {
    const hex = value.replace(/-/g, "");
    if (hex.length !== 32) {
        throw new CodecError("invalid uuid");
    }
    for (let index = 0; index < 32; index += 2) {
        w.byte(Number.parseInt(hex.slice(index, index + 2), 16));
    }
}

export function readUuid(r: Reader): string {
    const bytes = r.bytes(16);
    const hex = [...bytes].map((byte) => byte.toString(16).padStart(2, "0")).join("");
    return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

export function writeTime(value: number, w: Writer): void {
    w.varint(BigInt(Math.trunc(value)));
}

export function readTime(r: Reader): number {
    return Number(r.varint());
}

export function writeList<T>(value: readonly T[], w: Writer, encode: (item: T, w: Writer) => void): void {
    w.varint(BigInt(value.length));
    for (const item of value) {
        encode(item, w);
    }
}

export function readList<T>(r: Reader, decode: (r: Reader) => T): T[] {
    const count = Number(r.varint());
    const out: T[] = [];
    for (let index = 0; index < count; index += 1) {
        out.push(decode(r));
    }
    return out;
}

export function writeMap<K, V>(value: Map<K, V>, w: Writer, encodeKey: (key: K, w: Writer) => void, encodeValue: (value: V, w: Writer) => void): void {
    const entries = [...value.entries()].sort((left, right) => compareValues(left[0], right[0]));
    w.varint(BigInt(entries.length));
    for (const [key, item] of entries) {
        encodeKey(key, w);
        encodeValue(item, w);
    }
}

export function readMap<K, V>(r: Reader, decodeKey: (r: Reader) => K, decodeValue: (r: Reader) => V): Map<K, V> {
    const count = Number(r.varint());
    const out = new Map<K, V>();
    for (let index = 0; index < count; index += 1) {
        out.set(decodeKey(r), decodeValue(r));
    }
    return out;
}

export function writeOption<T>(value: T | null, w: Writer, encode: (value: T, w: Writer) => void): void {
    if (value === null) {
        w.byte(0);
    } else {
        w.byte(1);
        encode(value, w);
    }
}

export function readOption<T>(r: Reader, decode: (r: Reader) => T): T | null {
    return readBool(r) ? decode(r) : null;
}

export interface CallOptions {
    requestId?: string;
    timeoutMs?: number;
    headers?: Record<string, string>;
    signal?: AbortSignal;
}

export interface TransportOptions {
    signal?: AbortSignal;
}

export type Transport = (request: WireRequest, options?: TransportOptions) => Promise<WireResponse>;

export interface HttpTransportConfig {
    baseUrl: string;
    headers?: Record<string, string>;
    fetch?: typeof fetch;
}

export class ApsaError extends Error {
    constructor(
        readonly code: number,
        message: string,
        readonly retryAfterMs: number | null = null,
        readonly detailType: string | null = null,
        readonly detailPayload: Uint8Array | null = null,
    ) {
        super(message);
    }
}

export class CallError<E> extends Error {
    private constructor(readonly rpc: ApsaError | null, readonly domain: E | null) {
        super(rpc !== null ? rpc.message : "domain error");
    }

    static domain<E>(error: E): CallError<E> {
        return new CallError<E>(null, error);
    }

    static rpc<E>(error: ApsaError): CallError<E> {
        return new CallError<E>(error, null);
    }
}

export interface WireRequest {
    service: string;
    method: string;
    requestId: string | null;
    timeoutMs: number | null;
    headers: Record<string, string>;
    body: Uint8Array;
}

export interface WireResponse {
    headers: Record<string, string>;
    body: Uint8Array;
    error: ApsaError | null;
}

export function httpTransport(config: HttpTransportConfig): Transport {
    return async (request, options) => {
        const headers: Record<string, string> = {
            "content-type": "application/apsa",
            "accept": "application/apsa",
            ...config.headers,
            ...request.headers,
        };
        if (request.requestId !== null) {
            headers["x-apsa-request-id"] = request.requestId;
        }
        if (request.timeoutMs !== null) {
            headers["x-apsa-timeout-ms"] = String(request.timeoutMs);
        }
        const baseUrl = config.baseUrl.replace(/\/+$/, "");
        const url = `${baseUrl}/${request.service}/${request.method}`;
        const send = config.fetch ?? fetch;
        const response = await send(url, { method: "POST", headers, body: new Uint8Array(request.body), signal: options?.signal });
        const body = new Uint8Array(await response.arrayBuffer());
        if (response.ok) {
            return { headers: {}, body, error: null };
        }
        const code = Number(response.headers.get("x-apsa-code") ?? "10");
        const message = response.headers.get("x-apsa-message") ?? response.statusText;
        const retryAfter = response.headers.get("x-apsa-retry-after-ms");
        const detailType = response.headers.get("x-apsa-detail-type");
        return {
            headers: {},
            body: new Uint8Array(0),
            error: new ApsaError(
                code,
                message,
                retryAfter === null ? null : Number(retryAfter),
                detailType,
                detailType === null ? null : body,
            ),
        };
    };
}
"#;
