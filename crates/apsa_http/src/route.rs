#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Route {
    service: String,
    method: String,
}

impl Route {
    pub(crate) fn new(service: &str, method: &str) -> Option<Self> {
        Self::parse(&format!("/{service}/{method}"))
    }

    pub(crate) fn parse(target: &str) -> Option<Self> {
        let path = target.split('?').next()?;
        let rest = path.strip_prefix('/')?;
        let (service, method) = rest.split_once('/')?;
        if method.contains('/') {
            return None;
        }
        if !is_segment(service) || !is_segment(method) {
            return None;
        }
        let (namespace, name) = service.split_once('.')?;
        if !is_segment(namespace) || !is_segment(name) {
            return None;
        }
        Some(Self { service: service.to_owned(), method: method.to_owned() })
    }

    pub(crate) fn service(&self) -> &str {
        &self.service
    }

    pub(crate) fn method(&self) -> &str {
        &self.method
    }

    pub(crate) fn target(&self) -> String {
        format!("/{}/{}", self.service, self.method)
    }
}

fn is_segment(segment: &str) -> bool {
    !segment.is_empty() && !segment.bytes().any(|byte| byte.is_ascii_whitespace() || byte.is_ascii_control())
}
