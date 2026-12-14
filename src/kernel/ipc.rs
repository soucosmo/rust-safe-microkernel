use alloc::collections::{BTreeMap, VecDeque};
use alloc::string::String;

/// Identificador único de um endpoint de comunicação (mailbox) no microkernel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EndpointId(pub u32);

/// Conteúdo tipado trocado entre serviços via IPC.
#[derive(Debug, Clone)]
pub enum Payload {
    Ping(String),
    Pong(String),
    Shutdown,
}

/// Mensagem trafegada pelo barramento de IPC do microkernel.
#[derive(Debug, Clone)]
pub struct Message {
    pub sender: EndpointId,
    pub target: EndpointId,
    pub payload: Payload,
}

/// Erro retornado quando uma operação de IPC falha.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IpcError {
    EndpointNotFound,
    QueueFull,
}

/// Estatísticas acumuladas do barramento IPC.
#[derive(Debug, Clone, Copy)]
pub struct IpcStats {
    pub sent: u64,
    pub delivered: u64,
    pub dropped: u64,
}

/// Barramento de IPC baseado em filas limitadas (bounded mailboxes).
pub struct IpcBus {
    mailboxes: BTreeMap<EndpointId, VecDeque<Message>>,
    max_queue_len: usize,
    total_sent: u64,
    total_delivered: u64,
    total_dropped: u64,
}

impl IpcBus {
    pub fn new(max_queue_len: usize) -> Self {
        Self {
            mailboxes: BTreeMap::new(),
            max_queue_len,
            total_sent: 0,
            total_delivered: 0,
            total_dropped: 0,
        }
    }

    pub fn register_endpoint(&mut self, id: EndpointId) {
        self.mailboxes.entry(id).or_default();
    }

    pub fn send(&mut self, msg: Message) -> Result<(), IpcError> {
        let Some(queue) = self.mailboxes.get_mut(&msg.target) else {
            self.total_dropped = self.total_dropped.saturating_add(1);
            return Err(IpcError::EndpointNotFound);
        };

        if queue.len() >= self.max_queue_len {
            self.total_dropped = self.total_dropped.saturating_add(1);
            return Err(IpcError::QueueFull);
        }

        queue.push_back(msg);
        self.total_sent = self.total_sent.saturating_add(1);
        Ok(())
    }

    pub fn try_recv(&mut self, endpoint: EndpointId) -> Option<Message> {
        let queue = self.mailboxes.get_mut(&endpoint)?;
        let msg = queue.pop_front()?;
        self.total_delivered = self.total_delivered.saturating_add(1);
        Some(msg)
    }

    pub fn pending_count(&self, endpoint: EndpointId) -> usize {
        self.mailboxes.get(&endpoint).map_or(0, VecDeque::len)
    }

    pub fn stats(&self) -> IpcStats {
        IpcStats {
            sent: self.total_sent,
            delivered: self.total_delivered,
            dropped: self.total_dropped,
        }
    }
}
