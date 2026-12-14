use alloc::string::{String, ToString};
use core::fmt::Write;

use uefi::proto::console::text::Key;
use uefi::system;

use crate::kernel::ipc::{EndpointId, Payload};
use crate::kernel::scheduler::{KernelContext, Task, TaskState};

const MAX_INPUT_LEN: usize = 256;
const MAX_KEYS_PER_TICK: usize = 16;

/// Serviço interativo de Shell: lê teclado via UEFI, interpreta comandos e fala com outros serviços via IPC.
pub struct ShellService {
    endpoint: EndpointId,
    buffer: String,
    prompt_shown: bool,
}

impl ShellService {
    pub fn new(endpoint: EndpointId) -> Self {
        Self {
            endpoint,
            buffer: String::new(),
            prompt_shown: false,
        }
    }

    fn print(&self, s: &str) {
        system::with_stdout(|stdout| {
            let _ = stdout.write_str(s);
        });
    }

    fn println(&self, s: &str) {
        system::with_stdout(|stdout| {
            let _ = writeln!(stdout, "{s}");
        });
    }

    fn show_prompt(&mut self) {
        self.print("ukernel> ");
        if !self.buffer.is_empty() {
            self.print(&self.buffer);
        }
        self.prompt_shown = true;
    }

    fn handle_command(&mut self, line: &str, ctx: &mut KernelContext<'_>) {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            return;
        }

        let mut parts = trimmed.splitn(2, ' ');
        let cmd = parts.next().unwrap_or("");
        let arg = parts.next().unwrap_or("").trim();

        match cmd {
            "help" => {
                self.println("Comandos disponiveis:");
                self.println("  help        - mostra esta ajuda");
                self.println("  ps          - lista tarefas no escalonador");
                self.println("  services    - lista servicos registrados no catalogo");
                self.println("  ipc         - estatisticas do barramento IPC");
                self.println("  ping <msg>  - envia mensagem IPC para o servico 'echo'");
                self.println("  uptime      - mostra ticks do microkernel");
                self.println("  clear       - limpa a tela");
                self.println("  halt        - encerra o microkernel");
            }
            "ps" => {
                self.println("ID  NOME      EP   ESTADO    EXECUCOES  FILA");
                for t in ctx.tasks() {
                    let state = match t.state {
                        TaskState::Ready => "Ready",
                        TaskState::Finished => "Finished",
                    };
                    system::with_stdout(|stdout| {
                        let _ = writeln!(
                            stdout,
                            "{:<3} {:<9} {:<4} {:<9} {:<10} {}",
                            t.id.0, t.name, t.endpoint.0, state, t.runs, t.pending_msgs
                        );
                    });
                }
            }
            "services" => {
                self.println("Servicos registrados:");
                for (name, ep) in ctx.services() {
                    system::with_stdout(|stdout| {
                        let _ = writeln!(stdout, "  - {name} (endpoint {})", ep.0);
                    });
                }
            }
            "ipc" => {
                let stats = ctx.ipc_stats();
                system::with_stdout(|stdout| {
                    let _ = writeln!(
                        stdout,
                        "IPC -> enviadas: {}, entregues: {}, descartadas: {}",
                        stats.sent, stats.delivered, stats.dropped
                    );
                });
            }
            "ping" => {
                let text = if arg.is_empty() { "ola" } else { arg };
                match ctx.lookup_service("echo") {
                    Some(target) => {
                        if let Err(err) = ctx.send(target, Payload::Ping(text.to_string())) {
                            system::with_stdout(|stdout| {
                                let _ = writeln!(stdout, "Erro ao enviar IPC: {err:?}");
                            });
                        }
                    }
                    None => self.println("Servico 'echo' nao encontrado."),
                }
            }
            "uptime" => {
                let ticks = ctx.ticks();
                let approx_secs = ticks / 100;
                system::with_stdout(|stdout| {
                    let _ = writeln!(
                        stdout,
                        "Ticks: {ticks} (~{approx_secs}s a 100Hz cooperativos)"
                    );
                });
            }
            "clear" => {
                system::with_stdout(|stdout| {
                    let _ = stdout.clear();
                });
            }
            "halt" => {
                self.println("Encerrando microkernel em 2 fases...");
                ctx.request_shutdown();
            }
            _ => {
                system::with_stdout(|stdout| {
                    let _ = writeln!(
                        stdout,
                        "Comando desconhecido: '{cmd}'. Digite 'help'."
                    );
                });
            }
        }
    }
}

impl Task for ShellService {
    fn name(&self) -> &'static str {
        "shell"
    }

    fn endpoint(&self) -> EndpointId {
        self.endpoint
    }

    fn step(&mut self, ctx: &mut KernelContext<'_>) -> TaskState {
        // 1. Processa respostas IPC recebidas na própria mailbox
        while let Some(msg) = ctx.try_recv() {
            match msg.payload {
                Payload::Pong(reply) => {
                    self.println("");
                    system::with_stdout(|stdout| {
                        let _ = writeln!(stdout, "[ipc <- ep {}] {reply}", msg.sender.0);
                    });
                    self.prompt_shown = false;
                }
                Payload::Shutdown => return TaskState::Finished,
                _ => {}
            }
        }

        if !self.prompt_shown {
            self.show_prompt();
        }

        // 2. Drena até MAX_KEYS_PER_TICK teclas por tick via UEFI Input
        for _ in 0..MAX_KEYS_PER_TICK {
            let maybe_key = system::with_stdin(|stdin| stdin.read_key().ok().flatten());
            let Some(Key::Printable(ch)) = maybe_key else {
                break;
            };

            let c: char = ch.into();
            match c {
                '\r' | '\n' => {
                    self.println("");
                    let cmd = core::mem::take(&mut self.buffer);
                    self.handle_command(&cmd, ctx);
                    self.prompt_shown = false;
                    break;
                }
                '\u{0008}' | '\u{007f}' => {
                    if self.buffer.pop().is_some() {
                        self.print("\u{0008} \u{0008}");
                    }
                }
                c if !c.is_control() && self.buffer.len() < MAX_INPUT_LEN => {
                    self.buffer.push(c);
                    system::with_stdout(|stdout| {
                        let _ = write!(stdout, "{c}");
                    });
                }
                _ => {}
            }
        }

        TaskState::Ready
    }
}
