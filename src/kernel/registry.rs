use alloc::collections::BTreeMap;

use super::ipc::EndpointId;

/// Registro de serviços do microkernel: mapeia nomes legíveis para endpoints IPC.
pub struct ServiceRegistry {
    services: BTreeMap<&'static str, EndpointId>,
}

impl ServiceRegistry {
    pub fn new() -> Self {
        Self {
            services: BTreeMap::new(),
        }
    }

    pub fn register(&mut self, name: &'static str, endpoint: EndpointId) {
        self.services.insert(name, endpoint);
    }

    pub fn lookup(&self, name: &str) -> Option<EndpointId> {
        self.services.get(name).copied()
    }

    pub fn list(&self) -> impl Iterator<Item = (&'static str, EndpointId)> + '_ {
        self.services.iter().map(|(&name, &ep)| (name, ep))
    }
}
