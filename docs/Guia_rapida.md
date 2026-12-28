# Guía rápida · Universal Keyboard Stream Deck

## Arranque y uso diario

1. Ejecuta `streamdeck-rs.exe` (inicia el servicio en segundo plano y abre el panel).
2. Al cerrar la ventana con la **X**, la app sigue funcionando en la **bandeja del sistema** (junto al reloj).
3. Para abrir el panel: doble clic en el icono de la bandeja o vuelve a ejecutar `streamdeck-rs.exe`.
4. Para salir completamente: clic derecho en el icono de la bandeja → **Salir**.

## Configurar tus teclados (Universal)

1. Abre **Ajustes → Teclados conectados**.
2. Pulsa **Detectar / Actualizar** (también se actualiza solo).
3. En tu teclado habitual para escribir, pulsa **Usar como principal**.
4. En tu teclado secundario con driver **WinUSB**, pulsa **Usar como Stream Deck**.
   - Si tu teclado secundario aún aparece bajo **Teclados del sistema (Windows HID)**, asígnale el driver **WinUSB** usando [Zadig](https://zadig.akeo.ie/) (solo en la interfaz de teclado de ese dispositivo).
5. Los cambios se guardan automáticamente y se aplican en caliente sin reiniciar.

## Crear y editar macros

1. Ve a **Teclas y macros**.
2. Selecciona una tecla y elige el tipo de acción (**Programa**, **Comando**, **Sonido**, **OBS**, **Captura**, **URL**, **Carpeta**, **Hotkey**, **Multimedia**, **Texto** o **Multi**).
3. Usa **Probar acción** para comprobarla al instante.

## Integración con OBS Studio

1. Abre OBS Studio y habilita el servidor **obs-websocket 5.x** (Herramientas → Ajustes del servidor WebSocket).
2. Configura host, puerto y contraseña en **Ajustes → OBS Studio**.
3. Pulsa **Guardar y reconectar OBS**.

## Volver a usar un teclado WinUSB como teclado normal

Ejecuta PowerShell **como Administrador** (sustituyendo el VID y PID de tu teclado):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\Restaurar_teclado.ps1 -Vid 2A7A -Pid 6A23 -Interface 0
```

## Opciones útiles de línea de comandos

| Flag | Función |
|---|---|
| `--list-devices` | Lista todos los teclados detectados (WinUSB y Windows HID) |
| `--legacy-hid` | Activa el backend original (`hid_listener.rs`) |
| `--ui` | Abre solo la ventana de configuración |
| `--daemon` | Inicia silenciosamente en la bandeja del sistema |

## Archivos locales

* Configuración: `%APPDATA%\StreamDeckCasero\config.json`
* Registros: `%LOCALAPPDATA%\StreamDeckCasero\logs\app_rs.log`
* Capturas: `%USERPROFILE%\Pictures\Stream Deck Casero\Capturas`
