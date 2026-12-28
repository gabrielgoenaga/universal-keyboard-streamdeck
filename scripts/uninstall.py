"""Desinstalador para el usuario actual.

Elimina la app instalada, los accesos directos y el inicio automático.
Conserva la configuración salvo que se indique --purge-config.
No cambia el driver WinUSB del teclado: para devolverlo a teclado normal usa
scripts\\Restaurar_teclado_CASUE.ps1 (requiere administrador).

Uso:
    .venv\\Scripts\\python.exe scripts\\uninstall.py
    .venv\\Scripts\\python.exe scripts\\uninstall.py --purge-config
"""
from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

APP_NAME = "StreamDeckCasero"
CREATE_NO_WINDOW = 0x08000000


def _appdata_roaming() -> Path:
    return Path(os.environ.get("APPDATA") or str(Path.home() / "AppData" / "Roaming"))


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description="Desinstalar Stream Deck Casero")
    parser.add_argument("--purge-config", action="store_true", help="Eliminar también la configuración")
    parser.add_argument("--keep-app", action="store_true", help="No borrar la carpeta instalada (solo accesos y autoarranque)")
    args = parser.parse_args(argv)

    local = Path(os.environ.get("LOCALAPPDATA") or str(Path.home() / "AppData" / "Local"))
    dest = local / APP_NAME
    roaming = _appdata_roaming()
    startup = roaming / "Microsoft" / "Windows" / "Start Menu" / "Programs" / "Startup" / "Stream Deck Casero.lnk"
    start_menu = roaming / "Microsoft" / "Windows" / "Start Menu" / "Programs" / "Stream Deck Casero.lnk"
    desktop = Path.home() / "Desktop" / "Stream Deck Casero.lnk"

    print("Stream Deck Casero · desinstalación")
    # Detener instancias del usuario (instalada o workspace).
    ps = (
        "Get-CimInstance Win32_Process | Where-Object { $_.Name -like 'python*' -and "
        "($_.CommandLine -like '*StreamDeckCasero*run.pyw*' -or $_.CommandLine -like '*teclado*run.pyw*') } | "
        "ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }"
    )
    try:
        subprocess.run(["powershell", "-NoProfile", "-Command", ps], capture_output=True, timeout=25, creationflags=CREATE_NO_WINDOW)
    except Exception:
        pass
    time.sleep(0.8)

    for lnk in (startup, start_menu, desktop):
        try:
            if lnk.exists():
                lnk.unlink()
                print("  Eliminado:", lnk)
        except OSError as exc:
            print(f"  No se pudo eliminar {lnk}: {exc}")

    if args.purge_config:
        cfg_dir = roaming / APP_NAME
        try:
            if cfg_dir.exists():
                shutil.rmtree(cfg_dir, ignore_errors=True)
                print("  Configuración eliminada:", cfg_dir)
        except Exception as exc:
            print(f"  No se pudo eliminar la configuración: {exc}")
    else:
        print("  Configuración conservada en:", roaming / APP_NAME)

    if not args.keep_app and dest.exists():
        running_inside = False
        try:
            running_inside = Path(sys.executable).resolve().is_relative_to(dest.resolve())
        except Exception:
            running_inside = False
        if running_inside:
            # El propio Python instalado está en uso: borrar con un proceso diferido.
            cmd = f'timeout /t 2 /nobreak >nul & rmdir /s /q "{dest}"'
            subprocess.Popen(["cmd", "/c", cmd], creationflags=CREATE_NO_WINDOW, close_fds=True)
            print("  La carpeta instalada se eliminará en unos segundos:", dest)
        else:
            for _ in range(5):
                shutil.rmtree(dest, ignore_errors=True)
                if not dest.exists():
                    break
                time.sleep(0.6)
            if dest.exists():
                print(f"  No se pudo borrar por completo {dest}. Cierra la app y borra la carpeta manualmente.")
            else:
                print("  Carpeta instalada eliminada:", dest)

    print("Listo. El driver WinUSB del CASUE NO se ha modificado.")
    print("Para volver a usar el CASUE como teclado normal ejecuta como administrador:")
    print("  powershell -ExecutionPolicy Bypass -File scripts\\Restaurar_teclado_CASUE.ps1")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
