# Universal Keyboard Stream Deck (`streamdeck-rs`)

Aplicación nativa de alto rendimiento escrita en **Rust** para convertir cualquier teclado USB secundario compatible en una **Stream Deck** (panel de macros) en **Windows 10/11**, manteniendo tu teclado principal funcionando con total normalidad.

> **Estado de compatibilidad**: probado y compilado únicamente en **Windows (x64)**. Linux y macOS no están soportados ni verificados actualmente.

---

## Características principales

- **Detección universal de teclados**:
  - Enumera automáticamente **todos los teclados conectados** al equipo.
  - Combina **WinUSB (`nusb`)** para teclados exclusivos de Stream Deck con **Win32 Raw Input API** para listar teclados HID estándar (como tu teclado principal).
  - Diferencia dispositivos físicos aunque sean **del mismo modelo** usando número de serie, dirección/bus USB o ruta de instancia de Windows.
  - Detección automática de conexiones y desconexiones (**hot-plug**).
- **Asignación flexible y en caliente**:
  - Elige manualmente qué teclado es el **Principal** (para escribir normalmente; nunca se intercepta).
  - Elige uno o varios teclados **Stream Deck** secundarios con **perfil opcional independiente** para cada uno.
  - Los cambios se guardan automáticamente y se aplican en caliente sin reiniciar el daemon.
- **Modo Legacy de respaldo**:
  - La implementación original (`hid_listener.rs`) se conserva intacta y puede activarse desde **Ajustes** o con el flag `--legacy-hid`.
- **Integración nativa con OBS Studio**:
  - Cliente **obs-websocket 5.x** real (grabar, pausar, mutear micrófono, cambiar escenas, mostrar/ocultar fuentes, transmisión y búfer de repetición).
- **Amplio catálogo de acciones**:
  - Programa, Comando, Sonido (`WAV`, `MP3`, `OGG`, `FLAC`), OBS, Captura de pantalla, URL, Carpetas/Páginas, Atajo de teclado (Hotkey), Multimedia, Texto y Multi-acción.
- **Bajo consumo de recursos**:
  - Servicio en segundo plano ultra-ligero en la bandeja del sistema; la ventana gráfica (`eframe`/`egui`) se abre bajo demanda (`--ui`) y libera la memoria GPU al cerrarla.
- **Configuración persistente y segura**:
  - Guardado atómico en `%APPDATA%\StreamDeckCasero\config.json` con copia `.bak` automática.

---

## Cómo funciona

```text
Teclado secundario USB (interfaz de teclado)
        │  driver WinUSB (asignado con Zadig oficial)
        ▼
nusb (Rust puro, sin DLLs de libusb)  ──►  reportes HID boot de 8 bytes
        ▼
UniversalHidManager (hot-plug + anti-confusión por ID/puerto/serie)
        ▼
Motor de acciones  ──►  Programa · Comando · Sonido · OBS · Captura · Hotkey · Media · Texto · Multi
```

* Tu **teclado principal** usa el driver HID estándar de Windows y sigue escribiendo con normalidad.
* El **teclado secundario** asignado a **WinUSB** ya no envía pulsaciones a las ventanas activas de Windows; solo lo lee la aplicación.

---

## Requisitos y compilación

### Requisitos

- Windows 10 o Windows 11 (x64)
- [Rust](https://rustup.rs/) (toolchain estable)
- (Opcional) OBS Studio 28+ con el servidor **WebSocket** habilitado
- [Zadig](https://zadig.akeo.ie/) (herramienta oficial para asignar el driver WinUSB al teclado secundario)

### Compilar desde código fuente

```powershell
cd streamdeck-rs
cargo test
cargo build --release
```

El ejecutable quedará en `streamdeck-rs\target\release\streamdeck-rs.exe`.

---

## Configuración inicial

### 1. Preparar el teclado secundario con WinUSB (una sola vez)

1. Conecta el teclado secundario que quieres usar como Stream Deck.
2. Descarga y abre **Zadig** oficial (como administrador).
3. En el menú `Options`, marca **List All Devices**.
4. Selecciona cuidadosamente la interfaz de teclado de tu teclado secundario (generalmente `Interface 0` / `MI_00`). **Verifica el VID/PID para no modificar tu teclado principal.**
5. Elige **WinUSB** como driver destino y pulsa **Replace Driver** (o **Install Driver**).

### 2. Ejecutar y asignar teclados

Ejecuta `streamdeck-rs.exe`:

- Si no hay instancia previa, arranca el daemon en la bandeja del sistema y abre la ventana de configuración.
- Ve a **Ajustes → Teclados conectados (Universal)**.
- Pulsa **Detectar / Actualizar** para ver todos los teclados detectados.
- Marca tu teclado habitual con **Usar como principal**.
- Marca tu teclado WinUSB con **Usar como Stream Deck**.
- (Opcional) Si tienes varios teclados secundarios, puedes asignar un perfil diferente a cada uno.

### Opciones de línea de comandos

| Flag | Descripción |
|---|---|
| *(sin flags)* | Arranca el daemon y abre la UI (o pide al daemon activo que la muestre) |
| `--daemon` / `--tray` | Arranque silencioso en la bandeja del sistema |
| `--ui` | Abre solo la ventana de configuración (sin duplicar WinUSB ni bandeja) |
| `--list-devices` | Lista todos los teclados detectados (WinUSB y Windows HID) y sale |
| `--legacy-hid` | Fuerza el listener WinUSB original (`hid_listener.rs`) |
| `--standalone` | Modo legacy todo-en-uno (UI + WinUSB + bandeja en un solo proceso) |

---

## Restaurar un teclado WinUSB a teclado normal

1. Cierra la aplicación (clic derecho en el icono de bandeja → **Salir**).
2. Abre el **Administrador de dispositivos** de Windows.
3. Busca tu teclado bajo **Dispositivos de bus serie universal (USBDevice)**.
4. Clic derecho → **Desinstalar dispositivo**.
5. En el menú **Acción**, elige **Buscar cambios de hardware** (o desconecta y reconecta el teclado). Windows reinstalará el driver HID estándar.

---

## Solución de problemas frecuentes

| Problema | Solución |
|---|---|
| El teclado secundario no aparece como `WinUSB` | Abre Zadig con *List All Devices* y verifica que su interfaz `MI_00` tenga instalado el driver **WinUSB**. |
| Las pulsaciones del teclado secundario siguen escribiendo texto | Sigue usando el driver HID estándar de Windows; aún no tiene WinUSB asignado. |
| Tengo dos teclados del mismo modelo | El gestor universal los distingue por puerto/bus USB o ruta de instancia (`SN:` / `Puerto:` / `Inst:`). Si no coinciden de forma inequívoca, la app se niega a adivinar para no intercambiarlos. |
| OBS no responde | Asegúrate de que OBS esté abierto, con WebSocket 5.x habilitado, y verifica host/puerto/contraseña en **Ajustes → OBS Studio**. |
| Quiero volver al comportamiento anterior | Selecciona **Legacy (Original WinUSB)** en Ajustes o inicia con `streamdeck-rs.exe --legacy-hid`. |

---

## Contribuir

Consulta [CONTRIBUTING.md](CONTRIBUTING.md) y [CHANGELOG.md](CHANGELOG.md).

## Seguridad y privacidad

- La configuración local y cualquier contraseña de OBS se guardan únicamente en tu equipo (`%APPDATA%\StreamDeckCasero\config.json`).
- El archivo `.gitignore` excluye configuraciones personales, logs, respaldos y binarios compilados.

## Licencia

Pendiente de selección por el autor del repositorio (ver informe de preparación Open Source).
