use alloc::format;

use crate::kernel::ipc::{EndpointId, Payload};
use crate::kernel::scheduler::{KernelContext, Task, TaskState};

/// Serviço isolado de Echo: recebe mensagens `Ping` via IPC e responde com `Pong`.
pub struct EchoService {
    endpoint: EndpointId,
    handled: u64,
}

impl EchoService {
    pub fn new(endpoint: EndpointId) -> Self {
        Self {
            endpoint,
            handled: 0,
        }
    }
}

impl Task for EchoService {
    fn name(&self) -> &'static str {
        "echo"
    }

    fn endpoint(&self) -> EndpointId {
        self.endpoint
    }

    fn step(&mut self, ctx: &mut KernelContext<'_>) -> TaskState {
        while let Some(msg) = ctx.try_recv() {
            match msg.payload {
                Payload::Ping(text) => {
                    self.handled = self.handled.saturating_add(1);
                    let _ = ctx.send(
                        msg.sender,
                        Payload::Pong(format!("pong #{}: {}", self.handled, text)),
                    );
                }
                Payload::Shutdown => return TaskState::Finished,
                _ => {}
            }
        }
        TaskState::Ready
    }
}
