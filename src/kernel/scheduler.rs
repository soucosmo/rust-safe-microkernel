use alloc::boxed::Box;
use alloc::vec::Vec;

use super::ipc::{EndpointId, IpcBus, IpcError, IpcStats, Message, Payload};
use super::registry::ServiceRegistry;

/// Identificador único de tarefa gerenciada pelo escalonador.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TaskId(pub u32);

/// Estado atual de uma tarefa no escalonador cooperativo.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Ready,
    Finished,
}

/// Snapshot imutável de metadados de uma tarefa (para comandos como `ps`).
#[derive(Debug, Clone, Copy)]
pub struct TaskSnapshot {
    pub id: TaskId,
    pub name: &'static str,
    pub endpoint: EndpointId,
    pub state: TaskState,
    pub runs: u64,
    pub pending_msgs: usize,
}

/// Contexto passado às tarefas durante cada fatia de execução (syscall segura).
/// Garante isolamento: a tarefa só lê a própria mailbox e não pode falsificar `sender`.
pub struct KernelContext<'a> {
    current_endpoint: EndpointId,
    ipc: &'a mut IpcBus,
    registry: &'a ServiceRegistry,
    tasks_snapshot: &'a [TaskSnapshot],
    ticks: u64,
    shutdown_requested: &'a mut bool,
}

impl<'a> KernelContext<'a> {
    pub fn send(&mut self, target: EndpointId, payload: Payload) -> Result<(), IpcError> {
        let msg = Message {
            sender: self.current_endpoint,
            target,
            payload,
        };
        self.ipc.send(msg)
    }

    pub fn try_recv(&mut self) -> Option<Message> {
        self.ipc.try_recv(self.current_endpoint)
    }

    pub fn lookup_service(&self, name: &str) -> Option<EndpointId> {
        self.registry.lookup(name)
    }

    pub fn services(&self) -> impl Iterator<Item = (&'static str, EndpointId)> + '_ {
        self.registry.list()
    }

    pub fn tasks(&self) -> &[TaskSnapshot] {
        self.tasks_snapshot
    }

    pub fn ipc_stats(&self) -> IpcStats {
        self.ipc.stats()
    }

    pub fn ticks(&self) -> u64 {
        self.ticks
    }

    pub fn request_shutdown(&mut self) {
        *self.shutdown_requested = true;
    }
}

/// Contrato que todo serviço/tarefa do microkernel implementa.
pub trait Task {
    fn name(&self) -> &'static str;
    fn endpoint(&self) -> EndpointId;
    fn step(&mut self, ctx: &mut KernelContext<'_>) -> TaskState;
}

struct TaskEntry {
    id: TaskId,
    state: TaskState,
    runs: u64,
    task: Box<dyn Task>,
}

/// Núcleo mínimo do microkernel: gerencia IPC, registro de serviços e escalonamento.
pub struct MicroKernel {
    ipc: IpcBus,
    registry: ServiceRegistry,
    tasks: Vec<TaskEntry>,
    snapshots: Vec<TaskSnapshot>,
    next_task_id: u32,
    ticks: u64,
    shutdown_requested: bool,
    shutdown_broadcasted: bool,
    shutdown_drain_ticks: u8,
}

impl MicroKernel {
    const MAX_SHUTDOWN_DRAIN_TICKS: u8 = 5;

    pub fn new(max_queue_len: usize) -> Self {
        Self {
            ipc: IpcBus::new(max_queue_len),
            registry: ServiceRegistry::new(),
            tasks: Vec::new(),
            snapshots: Vec::new(),
            next_task_id: 1,
            ticks: 0,
            shutdown_requested: false,
            shutdown_broadcasted: false,
            shutdown_drain_ticks: 0,
        }
    }

    /// Registra uma nova tarefa/serviço no escalonador, no barramento IPC e no catálogo.
    pub fn spawn(&mut self, task: Box<dyn Task>) -> TaskId {
        let id = TaskId(self.next_task_id);
        self.next_task_id = self.next_task_id.saturating_add(1);

        let ep = task.endpoint();
        let name = task.name();
        self.ipc.register_endpoint(ep);
        self.registry.register(name, ep);

        self.tasks.push(TaskEntry {
            id,
            state: TaskState::Ready,
            runs: 0,
            task,
        });

        id
    }

    /// Executa uma rodada completa (round-robin) em todas as tarefas prontas.
    /// Retorna `false` quando todas as tarefas encerram ou o shutdown em 2 fases conclui.
    pub fn tick(&mut self) -> bool {
        self.ticks = self.ticks.saturating_add(1);

        // Fase 1 do shutdown: envia `Payload::Shutdown` a todas as tarefas ainda prontas
        if self.shutdown_requested && !self.shutdown_broadcasted {
            self.shutdown_broadcasted = true;
            for entry in &self.tasks {
                if entry.state == TaskState::Ready {
                    let _ = self.ipc.send(Message {
                        sender: EndpointId(0),
                        target: entry.task.endpoint(),
                        payload: Payload::Shutdown,
                    });
                }
            }
        }

        // Reutiliza o buffer de snapshots para evitar alocações a cada tick
        self.snapshots.clear();
        for entry in &self.tasks {
            self.snapshots.push(TaskSnapshot {
                id: entry.id,
                name: entry.task.name(),
                endpoint: entry.task.endpoint(),
                state: entry.state,
                runs: entry.runs,
                pending_msgs: self.ipc.pending_count(entry.task.endpoint()),
            });
        }

        let mut any_ready = false;

        for entry in &mut self.tasks {
            if entry.state != TaskState::Ready {
                continue;
            }
            any_ready = true;

            let mut ctx = KernelContext {
                current_endpoint: entry.task.endpoint(),
                ipc: &mut self.ipc,
                registry: &self.registry,
                tasks_snapshot: &self.snapshots,
                ticks: self.ticks,
                shutdown_requested: &mut self.shutdown_requested,
            };

            entry.state = entry.task.step(&mut ctx);
            entry.runs = entry.runs.saturating_add(1);
        }

        if !any_ready {
            return false;
        }

        if self.shutdown_broadcasted {
            self.shutdown_drain_ticks = self.shutdown_drain_ticks.saturating_add(1);
            let still_running = self.tasks.iter().any(|t| t.state == TaskState::Ready);
            if !still_running || self.shutdown_drain_ticks >= Self::MAX_SHUTDOWN_DRAIN_TICKS {
                return false;
            }
        }

        true
    }
}
