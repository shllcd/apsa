use apsa_idl::{AnnotationKind, Method, Service};

use crate::error::BuildError;
use crate::naming::{rust_ident, rust_string, snake_case, upper_snake};

use super::Renderer;

pub(crate) fn service(renderer: &mut Renderer<'_>, service: &Service) -> Result<(), BuildError> {
    let name =
        rust_ident(&service.name).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(service.name_span.start, reason)))?;
    let constant = format!("{}_SERVICE", upper_snake(&service.name));
    let namespace = renderer.program.module(renderer.module).map_or("", |module| module.schema.namespace.as_str());
    let qualified = format!("{namespace}.{}", service.name);

    renderer.line(format!("pub const {constant}: &str = {};", rust_string(&qualified)));
    renderer.blank();

    renderer.open(format!("pub trait {name}Service: ::core::marker::Send + ::core::marker::Sync + 'static {{"));
    for method in &service.methods {
        let method_name = method_ident(method, renderer)?;
        let input = renderer.ty(&method.input, &[])?;
        let error = error_type(renderer, method)?;
        let output = renderer.ty(&method.output, &[])?;
        renderer.line(format!(
            "fn {method_name}(&self, cx: &apsa::Ctx, req: {input}) -> impl ::core::future::Future<Output = ::core::result::Result<{output}, {error}>> + ::core::marker::Send;"
        ));
    }
    renderer.close("}");
    renderer.blank();

    server(renderer, service, &name, &constant)?;
    client(renderer, service, &name, &constant)?;
    Ok(())
}

fn server(renderer: &mut Renderer<'_>, service: &Service, name: &str, constant: &str) -> Result<(), BuildError> {
    renderer.line("#[derive(Clone)]");
    renderer.open(format!("pub struct {name}Server<T> {{"));
    renderer.line("inner: ::std::sync::Arc<T>,");
    renderer.close("}");
    renderer.blank();
    renderer.open(format!("impl<T> {name}Server<T> {{"));
    renderer.open("pub fn new(inner: T) -> Self {");
    renderer.line("Self { inner: ::std::sync::Arc::new(inner) }");
    renderer.close("}");
    renderer.close("}");
    renderer.blank();

    renderer.open(format!("impl<T: {name}Service> apsa::Service for {name}Server<T> {{"));
    renderer.open("async fn call<'a>(");
    renderer.line("&'a self,");
    renderer.line("cx: &'a apsa::Ctx,");
    renderer.line("req: apsa::wire::Request,");
    renderer.line(") -> ::core::result::Result<apsa::wire::Response, apsa::RpcError> {");
    renderer.open(format!("if req.service != {constant} {{"));
    renderer.line("return ::core::result::Result::Err(apsa::RpcError::new(apsa::Code::NotFound, \"unknown service\"));");
    renderer.close("}");
    renderer.open("let method = match req.method_id {");
    renderer.line("::core::option::Option::Some(id) => id,");
    renderer.open("::core::option::Option::None => match req.method.as_str() {");
    for method in &service.methods {
        renderer.line(format!("{} => {}u16,", rust_string(&method.name), method.ordinal));
    }
    renderer.line("_ => return ::core::result::Result::Err(apsa::RpcError::new(apsa::Code::Unimplemented, \"unknown method\")),");
    renderer.close("}");
    renderer.close("};");
    renderer.open("match method {");
    for method in &service.methods {
        renderer.open(format!("{}u16 => {{", method.ordinal));
        emit_server_method(renderer, method, constant)?;
        renderer.close("}");
    }
    renderer.line("_ => ::core::result::Result::Err(apsa::RpcError::new(apsa::Code::Unimplemented, \"unknown method\")),");
    renderer.close("}");
    renderer.close("}");
    renderer.close("}");
    renderer.blank();
    renderer.open(format!("impl<T: {name}Service> apsa::Routable for {name}Server<T> {{"));
    renderer.line(format!("const NAME: &'static str = {constant};"));
    renderer.close("}");
    renderer.blank();
    Ok(())
}

fn emit_server_method(renderer: &mut Renderer<'_>, method: &Method, constant: &str) -> Result<(), BuildError> {
    let method_name = method_ident(method, renderer)?;
    let input = renderer.ty(&method.input, &[])?;
    renderer.open(format!("let input = match apsa::codec::from_slice::<{input}>(&req.body) {{"));
    renderer.line("::core::result::Result::Ok(input) => input,");
    renderer.open("::core::result::Result::Err(error) => {");
    renderer.line("return ::core::result::Result::Err(apsa::RpcError::new(apsa::Code::Protocol, error.to_string()));");
    renderer.close("}");
    renderer.close("};");
    renderer.line(format!(
        "let cx = cx.with_service({constant}).with_method({}).with_idempotent({});",
        rust_string(&method.name),
        is_idempotent(method)
    ));
    renderer.open(format!("match self.inner.{method_name}(&cx, input).await {{"));
    renderer.line(
        "::core::result::Result::Ok(output) => ::core::result::Result::Ok(apsa::wire::Response::ok(apsa::Bytes::from(apsa::codec::to_vec(&output)))),",
    );
    if method.throws.is_some() {
        renderer.open("::core::result::Result::Err(error) => match error {");
        renderer.open("apsa::CallError::Domain(domain) => ::core::result::Result::Err(");
        renderer.line("apsa::RpcError::new(apsa::Code::InvalidArgument, \"domain error\").with_detail(&domain),");
        renderer.close("),");
        renderer.line("apsa::CallError::Rpc(rpc) => ::core::result::Result::Err(rpc),");
        renderer.close("},");
    } else {
        renderer.line("::core::result::Result::Err(error) => ::core::result::Result::Err(error),");
    }
    renderer.close("}");
    Ok(())
}

fn client(renderer: &mut Renderer<'_>, service: &Service, name: &str, constant: &str) -> Result<(), BuildError> {
    renderer.line("#[derive(Clone)]");
    renderer.open(format!("pub struct {name}Client {{"));
    renderer.line("channel: apsa::Channel,");
    renderer.close("}");
    renderer.blank();
    renderer.open(format!("impl {name}Client {{"));
    renderer.open("pub fn new(channel: apsa::Channel) -> Self {");
    renderer.line("Self { channel }");
    renderer.close("}");
    for method in &service.methods {
        renderer.blank();
        emit_client_method(renderer, method, constant)?;
    }
    renderer.close("}");
    renderer.blank();
    Ok(())
}

fn emit_client_method(renderer: &mut Renderer<'_>, method: &Method, constant: &str) -> Result<(), BuildError> {
    let method_name = method_ident(method, renderer)?;
    let input = renderer.ty(&method.input, &[])?;
    let output = renderer.ty(&method.output, &[])?;
    let error = error_type(renderer, method)?;
    let throws = match &method.throws {
        Some(throws) => Some(renderer.ty(throws, &[])?),
        None => None,
    };
    renderer
        .open(format!("pub async fn {method_name}(&self, cx: &apsa::Ctx, req: {input}) -> ::core::result::Result<{output}, {error}> {{"));
    renderer.line(format!(
        "let cx = cx.with_idempotent({}).with_service({constant}).with_method({});",
        is_idempotent(method),
        rust_string(&method.name)
    ));
    renderer.line("let mut headers = apsa::wire::Metadata::new();");
    renderer.open("for (name, value) in cx.metadata() {");
    renderer.line("headers.insert(name.clone(), value.clone());");
    renderer.close("}");
    renderer.open("let request = apsa::wire::Request {");
    renderer.line(format!("service: {constant}.to_owned(),"));
    renderer.line(format!("method: {}.to_owned(),", rust_string(&method.name)));
    renderer.line(format!("method_id: ::core::option::Option::Some({}u16),", method.ordinal));
    renderer.line("request_id: ::core::option::Option::Some(cx.request_id()),");
    renderer.line("timeout_ms: cx.remaining_ms(),");
    renderer.line("headers,");
    renderer.line("body: apsa::Bytes::from(apsa::codec::to_vec(&req)),");
    renderer.close("};");
    match &throws {
        Some(throws) => {
            renderer.open("let response = match self.channel.call(&cx, request).await {");
            renderer.line("::core::result::Result::Ok(response) => response,");
            renderer.open("::core::result::Result::Err(error) => {");
            renderer.open(format!("if error.detail_type() == ::core::option::Option::Some(::core::any::type_name::<{throws}>()) {{"));
            renderer.open(format!("match error.detail::<{throws}>() {{"));
            renderer.line("::core::result::Result::Ok(detail) => return ::core::result::Result::Err(apsa::CallError::Domain(detail)),");
            renderer.line("::core::result::Result::Err(_) => return ::core::result::Result::Err(apsa::CallError::Rpc(error)),");
            renderer.close("}");
            renderer.close("} else {");
            renderer.line("return ::core::result::Result::Err(apsa::CallError::Rpc(error));");
            renderer.close("}");
            renderer.close("}");
            renderer.close("};");
        }
        None => renderer.line("let response = self.channel.call(&cx, request).await?;"),
    }
    renderer.open("match response.body {");
    renderer.line(format!("::core::result::Result::Ok(body) => apsa::codec::from_slice::<{output}>(&body)"));
    renderer.indent += 1;
    match &throws {
        Some(_) => renderer.line(".map_err(|error| apsa::CallError::Rpc(apsa::RpcError::new(apsa::Code::Protocol, error.to_string()))),"),
        None => renderer.line(".map_err(|error| apsa::RpcError::new(apsa::Code::Protocol, error.to_string())),"),
    }
    renderer.indent -= 1;
    renderer.open("::core::result::Result::Err(error) => {");
    renderer.line("let rpc = apsa::RpcError::new(error.code, error.message);");
    renderer.open("let rpc = match error.retry_after_ms {");
    renderer.line("::core::option::Option::Some(retry_after_ms) => rpc.with_retry_after_ms(retry_after_ms),");
    renderer.line("::core::option::Option::None => rpc,");
    renderer.close("};");
    match &throws {
        Some(throws) => {
            renderer
                .open(format!("if error.detail_type.as_deref() == ::core::option::Option::Some(::core::any::type_name::<{throws}>()) {{"));
            renderer.open("match error.detail_payload.as_deref() {");
            renderer.open(format!("::core::option::Option::Some(payload) => match apsa::codec::from_slice::<{throws}>(payload) {{"));
            renderer.line("::core::result::Result::Ok(detail) => ::core::result::Result::Err(apsa::CallError::Domain(detail)),");
            renderer.line("::core::result::Result::Err(_) => ::core::result::Result::Err(apsa::CallError::Rpc(apsa::RpcError::new(apsa::Code::Protocol, \"invalid domain detail\"))),");
            renderer.close("},");
            renderer.line("::core::option::Option::None => ::core::result::Result::Err(apsa::CallError::Rpc(apsa::RpcError::new(apsa::Code::Protocol, \"missing domain detail\"))),");
            renderer.close("}");
            renderer.close("} else {");
            renderer.line("::core::result::Result::Err(apsa::CallError::Rpc(rpc))");
            renderer.close("}");
        }
        None => renderer.line("::core::result::Result::Err(rpc)"),
    }
    renderer.close("}");
    renderer.close("}");
    renderer.close("}");
    Ok(())
}

fn method_ident(method: &Method, renderer: &Renderer<'_>) -> Result<String, BuildError> {
    rust_ident(&snake_case(&method.name)).map_err(|reason| BuildError::InvalidIdentifier(renderer.error(method.name_span.start, reason)))
}

fn error_type(renderer: &Renderer<'_>, method: &Method) -> Result<String, BuildError> {
    match &method.throws {
        Some(throws) => Ok(format!("apsa::CallError<{}>", renderer.ty(throws, &[])?)),
        None => Ok("apsa::RpcError".to_owned()),
    }
}

fn is_idempotent(method: &Method) -> bool {
    method.annotations.iter().any(|annotation| matches!(annotation.kind, AnnotationKind::Idempotent))
}
