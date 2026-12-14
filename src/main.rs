#![no_std]
#![no_main]
#![forbid(unsafe_code)]

extern crate alloc;

mod kernel;
mod services;

use alloc::boxed::Box;
use core::fmt::Write;
use uefi::prelude::*;
use uefi::{boot, system};

use crate::kernel::ipc::EndpointId;
use crate::kernel::scheduler::MicroKernel;
use crate::services::echo::EchoService;
use crate::services::shell::ShellService;

#[entry]
fn main() -> Status {
    uefi::helpers::init().expect("falha ao inicializar helpers UEFI");

    system::with_stdout(|stdout| {
        let _ = stdout.clear();
        let _ = writeln!(stdout, "=============================================");
        let _ = writeln!(stdout, "  Rust Safe Microkernel v0.1 (UEFI x86_64)   ");
        let _ = writeln!(stdout, "  Zero unsafe (#![forbid(unsafe_code)])      ");
        let _ = writeln!(stdout, "=============================================");
        let _ = writeln!(stdout, "Digite 'help' para ver os comandos.\n");
    });

    let mut kernel = MicroKernel::new(32);
    kernel.spawn(Box::new(EchoService::new(EndpointId(1))));
    kernel.spawn(Box::new(ShellService::new(EndpointId(2))));

    // Loop principal do escalonador cooperativo (~100 Hz)
    while kernel.tick() {
        boot::stall(10_000);
    }

    system::with_stdout(|stdout| {
        let _ = writeln!(stdout, "Microkernel finalizado. Retornando ao firmware UEFI.");
    });

    Status::SUCCESS
}
