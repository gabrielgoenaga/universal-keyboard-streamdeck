# Guía de contribución

¡Gracias por tu interés en contribuir a **Universal Keyboard Stream Deck** (`streamdeck-rs`)!

## Requisitos de desarrollo

- **Sistema operativo**: Windows 10 o Windows 11 (x64)
- **Rust**: toolchain estable reciente (`rustup` + `cargo`)
- **Opcional**: OBS Studio 28+ con `obs-websocket` 5.x activado para probar integraciones de OBS
- **Opcional**: un teclado USB secundario con driver WinUSB (asignado mediante [Zadig](https://zadig.akeo.ie/))

## Estructura del repositorio

- `streamdeck-rs/src/main.rs`: punto de entrada y flags CLI (`--ui`, `--daemon`, `--tray`, `--standalone`, `--legacy-hid`, `--list-devices`)
- `streamdeck-rs/src/device_manager.rs`: detección universal multi-teclado (`nusb` WinUSB + Win32 Raw Input), hot-plug y cambio en caliente
- `streamdeck-rs/src/hid_listener.rs`: listener legacy WinUSB (conservado intacto para respaldo/rollback)
- `streamdeck-rs/src/config.rs`: modelos de configuración JSON con guardado atómico y retrocompatibilidad
- `streamdeck-rs/src/daemon.rs`: servicio en segundo plano con bandeja del sistema, IPC local y recarga en caliente
- `streamdeck-rs/src/ui.rs`: interfaz gráfica nativa con `eframe`/`egui`
- `streamdeck-rs/src/actions.rs`: ejecutor de acciones (programas, comandos, sonidos, OBS, capturas, hotkeys, multimedia, texto, macros)
- `streamdeck-rs/src/obs_service.rs`: cliente WebSocket 5.x para OBS Studio
- `assets/`: iconos y sonido de notificación predeterminado
- `scripts/`: scripts auxiliares de instalación, restauración de driver y utilidades

## Compilación y pruebas

```powershell
cd streamdeck-rs
cargo test
cargo build --release
```

Para inspeccionar qué teclados detecta tu equipo sin modificar el daemon activo:

```powershell
.\target\release\streamdeck-rs.exe --list-devices
```

## Normas para Pull Requests

1. **No rompas la retrocompatibilidad** de `config.json`: usa `#[serde(default)]` en campos nuevos.
2. **Conserva el modo legacy** (`hid_listener.rs` y `--legacy-hid`) hasta que cualquier cambio de entrada haya sido validado con hardware real.
3. **Privacidad**: no subas archivos `config.json`, logs, respaldos, rutas personales (`C:\Users\...`), contraseñas ni IDs específicos de tu equipo como valores obligatorios.
4. Ejecuta `cargo test` y describe claramente qué probaste y qué hardware usaste (o si no pudiste verificar con hardware físico).
5. Mantén los cambios enfocados y en el estilo idiomatico de Rust.
