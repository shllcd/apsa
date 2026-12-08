use std::collections::BTreeMap;
use std::future::Future;
use std::sync::Arc;

use apsa_wire::{Request, Response};

use crate::context::Ctx;
use crate::error::{Code, RpcError};
use crate::service::{DynService, Layer, Routable, Service};

#[derive(Clone, Debug, Default)]
pub struct Router {
    routes: Arc<BTreeMap<&'static str, DynService>>,
}

impl Router {
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    #[must_use]
    pub fn mount<S: Routable>(self, service: S) -> Self {
        self.edit(|routes| {
            routes.insert(S::NAME, DynService::new(service));
        })
    }

    #[must_use]
    pub fn merge(self, other: Self) -> Self {
        self.edit(|routes| {
            routes.extend(other.routes.iter().map(|(name, service)| (*name, service.clone())));
        })
    }

    #[must_use]
    pub fn layer<L>(self, layer: L) -> Self
    where
        L: Layer<DynService> + Clone + Send + Sync + 'static,
    {
        if self.routes.is_empty() {
            return self;
        }
        self.edit(|routes| {
            for service in routes.values_mut() {
                *service = DynService::new(layer.clone().layer(service.clone()));
            }
        })
    }

    fn edit(self, edit: impl FnOnce(&mut BTreeMap<&'static str, DynService>)) -> Self {
        let mut routes = self.routes;
        edit(Arc::make_mut(&mut routes));
        Self { routes }
    }
}

impl Service for Router {
    fn call<'a>(&'a self, cx: &'a Ctx, req: Request) -> impl Future<Output = Result<Response, RpcError>> + Send + 'a {
        let route = self.routes.get(req.service.as_str()).cloned();
        let service = req.service.clone();
        async move {
            match route {
                Some(route) => route.call(cx, req).await,
                None => Err(RpcError::new(Code::Unimplemented, format!("unknown service {service}"))),
            }
        }
    }
}
