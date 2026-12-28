"""Instalador para el usuario actual (sin administrador).

Copia la aplicación y su entorno Python a %LOCALAPPDATA%\\StreamDeckCasero,
migra la ruta del sonido predeterminado, crea los accesos directos, activa el
inicio con Windows y (opcionalmente) arranca la app en segundo plano.

Uso:
    .venv\\Scripts\\python.exe scripts\\install.py
    .venv\\Scripts\\python.exe scripts\\install.py --no-start
"""
from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
APP_NAME = "StreamDeckCasero"
DEST = Path(os.environ.get("LOCALAPPDATA") or str(Path.home() / "AppData" / "Local")) / APP_NAME
CREATE_NO_WINDOW = 0x08000000
DETACHED_PROCESS = 0x00000008
CREATE_NEW_PROCESS_GROUP = 0x00000200


def log(msg: str) -> None:
    print(msg, flush=True)


def stop_running(dest: Path) -> None:
    """Detiene instancias de la app (instalada o desde el workspace) sin tocar OBS."""
    patterns = [str(dest).replace("'", "''"), str(ROOT).replace("'", "''")]
    like = " -or ".join(f"$_.CommandLine -like '*{p}*run.pyw*'" for p in patterns)
    ps = (
        "Get-CimInstance Win32_Process | Where-Object { $_.Name -like 'python*' -and ("
        + like
        + ") } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }"
    )
    try:
        subprocess.run(
            ["powershell", "-NoProfile", "-Command", ps],
            capture_output=True,
            text=True,
            timeout=25,
            creationflags=CREATE_NO_WINDOW,
        )
    except Exception as exc:
        log(f"  Aviso: no se pudo comprobar procesos en ejecución: {exc}")
    time.sleep(0.8)


def copy_tree(src: Path, dst: Path, ignore=None) -> None:
    if not src.exists():
        return
    shutil.copytree(src, dst, dirs_exist_ok=True, ignore=ignore)


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description="Instalar Stream Deck Casero")
    parser.add_argument("--no-start", action="store_true", help="No iniciar la app al terminar")
    parser.add_argument("--dest", default=str(DEST), help=argparse.SUPPRESS)
    args = parser.parse_args(argv)
    dest = Path(args.dest).expanduser().resolve()

    log("Stream Deck Casero · instalación para el usuario actual")
    log(f"Origen : {ROOT}")
    log(f"Destino: {dest}")
    if not (ROOT / ".venv" / "Scripts" / "python.exe").exists():
        log("ERROR: no se encontró el entorno .venv del proyecto.")
        return 1
    if not (ROOT / "streamdeck" / "app.py").exists():
        log("ERROR: no se encontró el paquete streamdeck.")
        return 1

    log("1/5 Deteniendo instancias anteriores…")
    stop_running(dest)
    paths_to_remove = [dest / "streamdeck", dest / "assets", dest / "scripts", dest / "docs"]
    for p in paths_to_remove:
        if p.exists():
            shutil.rmtree(p, ignore_errors=True)

    log("2/5 Copiando la aplicación…")
    dest.mkdir(parents=True, exist_ok=True)
    ignore = shutil.ignore_patterns("__pycache__", "*.pyc", "*.pyo")
    copy_tree(ROOT / "streamdeck", dest / "streamdeck", ignore=ignore)
    copy_tree(ROOT / "assets", dest / "assets")
    copy_tree(ROOT / "scripts", dest / "scripts", ignore=ignore)
    docs = ROOT / "docs"
    if docs.exists():
        copy_tree(docs, dest / "docs")
    for fname in ("run.pyw", "run.py", "README.md"):
        src = ROOT / fname
        if src.exists():
            shutil.copy2(src, dest / fname)

    log("3/5 Copiando el entorno Python (.venv)…")
    src_venv = ROOT / ".venv"
    dst_venv = dest / ".venv"
    # Si ya existe un venv instalado, se actualiza sin borrar el ejecutable en uso.
    copy_tree(src_venv, dst_venv, ignore=shutil.ignore_patterns("__pycache__", "*.pyc"))
    dst_python = dst_venv / "Scripts" / "python.exe"
    dst_pythonw = dst_venv / "Scripts" / "pythonw.exe"
    if not dst_python.exists():
        log("ERROR: no se pudo copiar el entorno Python.")
        return 1

    log("4/5 Migrando configuración y creando accesos directos…")
    # Ajustar la ruta del sonido por defecto si apuntaba a los recursos del workspace.
    old_sound = str((ROOT / "assets" / "sounds" / "notificacion.wav").resolve())
    new_sound = str((dest / "assets" / "sounds" / "notificacion.wav").resolve())
    env = dict(os.environ)
    env["STREAMDECK_HOME"] = str(ROOT)
    sys.path.insert(0, str(ROOT))
    try:
        from streamdeck.config import ConfigManager

        cfg = ConfigManager()
        changed = False
        for profile in cfg.data.get("profiles", {}).values():
            for action in profile.get("bindings", {}).values():
                if action.get("type") == "sound" and action.get("path") == old_sound:
                    action["path"] = new_sound
                    changed = True
        sound_dir = cfg.data.get("settings", {}).get("paths", {}).get("sounds")
        if sound_dir and Path(sound_dir).resolve() == (ROOT / "assets" / "sounds").resolve():
            cfg.data["settings"]["paths"]["sounds"] = str((dest / "assets" / "sounds").resolve())
            changed = True
        if changed:
            cfg.save(notify=False)
            log("  Configuración migrada a la carpeta instalada.")
        else:
            log("  Configuración existente conservada.")
    except Exception as exc:
        log(f"  Aviso al migrar la configuración: {exc}")

    try:
        r = subprocess.run(
            [str(dst_python), "-m", "streamdeck.autostart", "--enable", "--shortcuts"],
            cwd=str(dest),
            capture_output=True,
            text=True,
            timeout=60,
            creationflags=CREATE_NO_WINDOW,
        )
        if r.returncode != 0:
            log("  Aviso: no se pudieron crear los accesos directos:")
            log((r.stdout or "") + (r.stderr or ""))
        else:
            for line in (r.stdout or "").splitlines():
                log("  " + line)
    except Exception as exc:
        log(f"  Aviso al crear accesos directos: {exc}")

    log("5/5 Verificando la instalación…")
    if not dst_pythonw.exists():
        dst_pythonw = dst_python
    log(f"  Instalación copiada en: {dest}")
    log(f"  Ejecutable: {dst_pythonw}")

    if not args.no_start:
        try:
            subprocess.Popen(
                [str(dst_pythonw), str(dest / "run.pyw"), "--background"],
                cwd=str(dest),
                close_fds=True,
                creationflags=DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP,
            )
            time.sleep(3.0)
            log("  Aplicación iniciada en segundo plano (icono en la bandeja del sistema).")
        except Exception as exc:
            log(f"  Aviso: no se pudo iniciar automáticamente: {exc}")
    log("Instalación completada.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
