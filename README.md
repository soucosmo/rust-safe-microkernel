# Rust Safe Microkernel (UEFI x86_64)

Microkernel didático escrito em Rust **100% safe** (`#![forbid(unsafe_code)]`), compilado para `x86_64-unknown-uefi`.

## Arquitetura

- **Core (`src/kernel/`)**:
  - `ipc.rs`: barramento de mensagens com filas limitadas (`bounded mailboxes`) e contadores de enviadas, entregues e descartadas.
  - `scheduler.rs`: escalonador cooperativo round-robin (~100 Hz), isolamento de endpoints (nenhuma tarefa lê fila alheia ou falsifica `sender`), zero alocação no heap durante o `tick()` e shutdown em 2 fases.
  - `registry.rs`: catálogo de serviços (`nome -> EndpointId`).
- **Serviços (`src/services/`)**:
  - `echo.rs`: serviço isolado que responde `Payload::Ping` com `Payload::Pong`.
  - `shell.rs`: shell interativo via teclado/console UEFI (`help`, `ps`, `services`, `ipc`, `ping <msg>`, `uptime`, `clear`, `halt`).

## Como compilar

```bash
rustup target add x86_64-unknown-uefi
cargo build --release
mkdir -p esp/EFI/BOOT
cp target/x86_64-unknown-uefi/release/microkernel.efi esp/EFI/BOOT/BOOTX64.EFI
```

## Como testar em VM (QEMU + OVMF)

```bash
qemu-system-x86_64 \
  -bios /usr/share/OVMF/OVMF_CODE.fd \
  -drive format=raw,file=fat:rw:esp \
  -net none
```

No VirtualBox ou VMware, habilite **EFI/UEFI** e monte um disco FAT32 contendo `EFI/BOOT/BOOTX64.EFI`.
