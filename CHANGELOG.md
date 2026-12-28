# Changelog

Todos los cambios notables de **Universal Keyboard Stream Deck** (`streamdeck-rs`) se documentan en este archivo.

## [2.1.0] - 2026-12-28

### Añadido
- **Gestor universal de teclados (`device_manager.rs`)**:
  - Detección automática combinando **WinUSB (`nusb`)** para teclados exclusivos de Stream Deck y **Win32 Raw Input API** para listar teclados HID normales del sistema.
  - Identificación única por número de serie, topología USB (`bus-addr`) o ruta de instancia de Windows, evitando confundir dos teclados del mismo modelo.
  - Detección de conexión/desconexión (hot-plug) periódica en segundo plano.
  - Soporte para **múltiples teclados secundarios simultáneos**, cada uno con interruptor de activación y perfil opcional independiente.
  - Cambio de asignaciones en caliente desde la pestaña **Ajustes** sin reiniciar el daemon.
- **Protección y rollback**:
  - Se conserva intacto `hid_listener.rs` (backend legacy original).
  - Nuevo flag CLI `--legacy-hid` y selector en **Ajustes** para alternar entre modo Universal y Legacy.
  - Nuevo flag CLI `--list-devices` para diagnóstico rápido de dispositivos detectados.
- **Tests unitarios en Rust** cubriendo parseo de rutas Windows, diferenciación de teclados idénticos, rechazo seguro de coincidencias ambiguas y retrocompatibilidad de `config.json`.
- **Preparación Open Source**: `.gitignore`, `CONTRIBUTING.md`, `CHANGELOG.md` y `README.md` actualizado y libre de datos personales.

### Cambiado
- `config.rs`: añadido `UniversalDeviceSettings` con `#[serde(default)]` para retrocompatibilidad total con archivos `config.json` existentes.
- `daemon.rs`: integración del gestor universal y recarga en caliente de dispositivos cuando cambia `config.json`.
- `ui.rs`: panel interactivo **Teclados conectados (Universal)** en Ajustes y etiquetas genéricas en la barra lateral.

## [2.0.0] - 2026-12-27

### Añadido
- Migración completa a aplicación nativa en Rust (`streamdeck-rs`) con `eframe`/`egui`, `nusb` (WinUSB sin libusb DLL), `rodio`, `tray-icon` y cliente nativo OBS WebSocket 5.x.
- Modo daemon ultra-ligero con UI bajo demanda (`--ui`), IPC local (`127.0.0.1:47291`) y guardado atómico con debounce.
- Acciones ampliadas: Programa, Comando, Sonido, OBS, Captura, URL, Carpeta/Volver, Atajo de teclado (Hotkey), Multimedia, Texto y Multi-acción.
