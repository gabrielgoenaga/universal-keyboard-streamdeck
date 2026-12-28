"""Verificación funcional completa de Stream Deck Casero.

Comprueba:
  * captura del CASUE por WinUSB (apertura real del endpoint 0x81)
  * canal de eventos HID -> cola -> acciones -> eventos (reportes sintéticos)
  * F1..F10 reales: OBS (grabar/pausar/detener/micrófono/escena), Minecraft, Discord,
    captura de pantalla, sonido y editor de vídeo
  * tipo Comando y perfiles (crear, activar, persistir en disco, eliminar)
  * conexión WebSocket real con OBS Studio

Nota: las pulsaciones físicas del teclado no se pueden simular por software; este
script inyecta reportes HID de arranque en el mismo objeto que lee el endpoint USB,
por lo que valida todo el camino salvo el contacto físico con las teclas.

Uso:  .venv\\Scripts\\python.exe scripts\\verify_all.py
"""
from __future__ import annotations

import csv
import io
import json
import os
import re
import subprocess
import sys
import time
from datetime import datetime
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from streamdeck import paths  # noqa: E402
from streamdeck.config import ConfigManager  # noqa: E402
from streamdeck.controller import Controller  # noqa: E402
from streamdeck.keycodes import name_to_usage  # noqa: E402

CREATE_NO_WINDOW = 0x08000000
REPORT: list[dict] = []


def out(text: str = "") -> None:
    try:
        print(text, flush=True)
    except UnicodeEncodeError:
        print(text.encode("ascii", "replace").decode("ascii"), flush=True)


def check(name: str, ok: bool, detail: str = "") -> bool:
    REPORT.append({"name": name, "ok": bool(ok), "detail": detail, "time": datetime.now().isoformat(timespec="seconds")})
    out(f"[{'OK  ' if ok else 'FALLO'}] {name}" + (f" — {detail}" if detail else ""))
    return bool(ok)


def wait_for(predicate, timeout: float = 10.0, interval: float = 0.12):
    end = time.time() + timeout
    while time.time() < end:
        try:
            value = predicate()
        except Exception:
            value = None
        if value:
            return value
        time.sleep(interval)
    try:
        return predicate()
    except Exception:
        return None


def list_processes() -> dict[int, str]:
    try:
        raw = subprocess.check_output(
            ["tasklist", "/FO", "CSV", "/NH"], stderr=subprocess.DEVNULL, creationflags=CREATE_NO_WINDOW
        )
        text = raw.decode("mbcs", errors="replace")
        procs: dict[int, str] = {}
        for row in csv.reader(io.StringIO(text)):
            if len(row) >= 2:
                try:
                    procs[int(row[1])] = row[0]
                except ValueError:
                    pass
        return procs
    except Exception:
        return {}


def kill_pids(pids, verbose: bool = False) -> None:
    for pid in pids:
        subprocess.run(
            ["taskkill", "/PID", str(pid), "/T", "/F"],
            capture_output=True,
            creationflags=CREATE_NO_WINDOW,
        )
        if verbose:
            out(f"    proceso terminado: {pid}")


def main() -> int:
    out("=" * 78)
    out("VERIFICACIÓN FUNCIONAL · STREAM DECK CASERO")
    out("=" * 78)
    config = ConfigManager()
    if config.active_profile_name != "Principal":
        config.set_active_profile("Principal")
    controller = Controller(config, obs_monitor_interval=0.8)
    events: list[tuple[str, dict]] = []

    def on_event(event: str, payload: dict) -> None:
        events.append((event, payload))

    controller.add_listener(on_event)
    controller.start()

    def results_since(index: int, key: str):
        return [p for e, p in events[index:] if e == "action_result" and p.get("key") == key]

    def press(key: str, wait: float = 0.12) -> None:
        usage = name_to_usage(key)
        if usage is None:
            raise ValueError(f"Tecla desconocida: {key}")
        controller.listener.process_report(bytes([0, 0, usage, 0, 0, 0, 0, 0]))
        time.sleep(wait)
        controller.listener.process_report(bytes(8))

    def trigger(key: str, timeout: float = 12.0, wait: float = 0.12):
        idx = len(events)
        press(key, wait)
        found = wait_for(lambda: results_since(idx, key) or None, timeout)
        if not found:
            return None
        return found[-1]

    try:
        # ------------------------------------------------------------------ 1
        out("\n1) DISPOSITIVO Y CONEXIONES")
        connected = wait_for(lambda: controller.device_state == "connected", 8)
        out(f"  info: {controller.device_info}")
        check(
            "CASUE abierto por WinUSB (interfaz 0, endpoint 0x81)",
            bool(connected)
            and int(controller.device_info.get("vendor_id", 0)) == 0x2A7A
            and int(controller.device_info.get("product_id", 0)) == 0x6A23,
            str(controller.device_info.get("bus_address", "")) + " " + str(controller.device_info.get("endpoint_hex", "")),
        )
        controller.refresh_obs_sync()
        obs_state = controller.obs_state
        check(
            "Conexión WebSocket real con OBS Studio",
            bool(obs_state.get("connected")),
            f"OBS {obs_state.get('version', '?')} · WebSocket {obs_state.get('websocket_version', '?')}",
        )
        if not obs_state.get("connected"):
            out("  OBS no está conectado; se omite el bloque de acciones OBS.")
        mic_name = "Microfono"
        audio_inputs = controller.obs.audio_input_names()
        if audio_inputs and mic_name not in audio_inputs:
            mic_name = audio_inputs[0]
        scenes, _current = controller.obs.cached_scenes()
        out(f"  Escenas OBS: {scenes}; micrófono de prueba: {mic_name}")

        # ------------------------------------------------------------------ 2
        out("\n2) OBS: F1 GRABAR, F3 PAUSA/REANUDAR, F2 DETENER")
        if obs_state.get("connected"):
            controller.obs.set_mic(mic_name, False) if mic_name in audio_inputs else None
            if controller.obs.get_record_status()["active"]:
                controller.obs.stop_recording()
                time.sleep(0.8)
            r = trigger("F1", 10)
            rec = controller.obs.get_record_status()
            check("F1 inicia grabación", bool(r and r.get("ok")) and rec["active"] and not rec["paused"], (r or {}).get("message", "sin resultado") + f" · timecode {rec.get('timecode')}")
            time.sleep(1.2)
            r = trigger("F3", 10)
            rec = controller.obs.get_record_status()
            check("F3 pausa la grabación", bool(r and r.get("ok")) and rec["active"] and rec["paused"], (r or {}).get("message", ""))
            time.sleep(0.8)
            r = trigger("F3", 10)
            rec = controller.obs.get_record_status()
            check("F3 reanuda la grabación", bool(r and r.get("ok")) and rec["active"] and not rec["paused"], (r or {}).get("message", ""))
            time.sleep(0.8)
            r = trigger("F2", 12)
            stopped = wait_for(lambda: not controller.obs.get_record_status()["active"], 6)
            rec = controller.obs.get_record_status()
            check(
                "F2 detiene la grabación",
                bool(r and r.get("ok")) and bool(stopped) and not rec["active"],
                (r or {}).get("message", "") + f" · activa={rec['active']}",
            )

            out("\n3) OBS: F4 MICRÓFONO Y F5 CAMBIO DE ESCENA")
            if mic_name:
                muted0 = controller.obs._mic_state(mic_name)
                r = trigger("F4", 10)
                muted1 = controller.obs._mic_state(mic_name)
                check("F4 silencia/activa el micrófono", bool(r and r.get("ok")) and muted1 != muted0, f"{muted0} -> {muted1}")
                r = trigger("F4", 10)
                muted2 = controller.obs._mic_state(mic_name)
                check("F4 restaura el estado del micrófono", bool(r and r.get("ok")) and muted2 == muted0, f"{muted1} -> {muted2}")
            else:
                check("F4 micrófono", False, "OBS no tiene fuentes de audio")

            temp_scene = "Verificacion StreamDeck"
            try:
                # Nos aseguramos de partir de la escena original y de tener 2 escenas.
                if temp_scene in scenes:
                    controller.obs._request("RemoveScene", {"sceneName": temp_scene})
                base_scene = scenes[0] if scenes else "Escena"
                controller.obs.set_scene(base_scene)
                controller.obs._request("CreateScene", {"sceneName": temp_scene})
                time.sleep(0.4)
                before = controller.obs.cached_scenes()[1] or base_scene
                r = trigger("F5", 10)
                after = controller.obs.cached_scenes()[1]
                # cached_scenes puede estar desactualizado; preguntamos en directo.
                live = controller.obs._request("GetCurrentProgramScene") or {}
                after_live = str(live.get("currentProgramSceneName", "") or after)
                check("F5 cambia a la siguiente escena", bool(r and r.get("ok")) and after_live != before, f"{before} -> {after_live} · {(r or {}).get('message', '')}")
                controller.obs.refresh_lists()
                r2 = trigger("F5", 10)
                live2 = controller.obs._request("GetCurrentProgramScene") or {}
                after2 = str(live2.get("currentProgramSceneName", "") or "")
                check("F5 vuelve a la escena original", bool(r2 and r2.get("ok")) and after2 == before, f"{after_live} -> {after2}")
            finally:
                try:
                    controller.obs._request("RemoveScene", {"sceneName": temp_scene})
                except Exception:
                    pass
                try:
                    controller.obs.set_scene(base_scene)
                except Exception:
                    pass
                controller.obs.refresh_lists()
        else:
            check("Acciones OBS F1-F5", False, "OBS no disponible")

        # ------------------------------------------------------------------ 4
        out("\n4) PROGRAMAS: F6 MINECRAFT, F7 DISCORD, F10 EDITOR DE VÍDEO")
        # Minecraft (el iniciador de Microsoft Store puede mostrarse como Minecraft.exe
        # o como GamingServicesUI.exe / GameLaunchHelper.exe con ventana "Minecraft Launcher")
        import win32gui

        def minecraft_windows() -> list[str]:
            titles: list[str] = []

            def _cb(hwnd, _extra):
                try:
                    if win32gui.IsWindowVisible(hwnd):
                        title = win32gui.GetWindowText(hwnd)
                        # Solo ventanas del iniciador/juego, no imágenes u otros archivos
                        # cuyo nombre contenga "minecraft".
                        if re.match(r"^minecraft(\s+(launcher|for windows))?(\s|$)", title.strip(), re.I):
                            titles.append(title)
                except Exception:
                    pass
                return True

            win32gui.EnumWindows(_cb, None)
            return titles

        mc_pattern = re.compile(r"minecraft|gamelaunch|gamingservicesui", re.I)
        before = list_processes()
        existing_windows = minecraft_windows()
        r = trigger("F6", 12, wait=0.08)
        ok = bool(r and r.get("ok"))
        new_mc: list[int] = []

        def _mc_found():
            nuevos = [pid for pid, name in list_processes().items() if pid not in before and mc_pattern.search(name)]
            ventanas = minecraft_windows()
            if nuevos or (ventanas and not existing_windows):
                return (nuevos, ventanas)
            return None

        if ok:
            found = wait_for(_mc_found, 30) or ([], [])
            new_mc = found[0]
            mc_titles = found[1]
        else:
            mc_titles = []
        mc_ok = ok and (bool(new_mc) or bool(mc_titles) or bool(existing_windows))
        check(
            "F6 abre Minecraft Launcher",
            mc_ok,
            f"{(r or {}).get('message', '')} · procesos nuevos: {[list_processes().get(p) for p in new_mc]}"
            + (f" · ventanas: {mc_titles}" if mc_titles else "")
            + (" · ya estaba abierto" if existing_windows and not new_mc else ""),
        )
        if mc_ok and not existing_windows:
            # La ventana del iniciador puede aparecer antes de que sus procesos sean
            # visibles en tasklist y Minecraft.exe tarda unos segundos más en abrirse:
            # se cierran todos los procesos nuevos que vayan surgiendo.
            for _ in range(7):
                time.sleep(1.0)
                extra = [pid for pid, name in list_processes().items() if pid not in before and mc_pattern.search(name)]
                if extra:
                    kill_pids(sorted(set(extra)))

        # Discord (puede estar ya abierto)
        before = list_processes()
        r = trigger("F7", 12, wait=0.08)
        ok = bool(r and r.get("ok"))
        time.sleep(3.0)
        after = list_processes()
        new_discord = [pid for pid, name in after.items() if pid not in before and "discord" in name.lower()]
        existing = [pid for pid, name in before.items() if "discord" in name.lower()]
        check(
            "F7 abre Discord",
            ok and (bool(new_discord) or bool(existing)),
            f"{(r or {}).get('message', '')} · Discord ya estaba abierto ({len(existing)} procesos) · nuevos: {len(new_discord)}",
        )
        if new_discord:
            # Solo cerramos procesos nuevos que no formen parte de la instancia ya abierta.
            pass

        # Editor de vídeo
        before = list_processes()
        r = trigger("F10", 12, wait=0.08)
        ok = bool(r and r.get("ok"))
        new_resolve: list[int] = []
        if ok:
            found = wait_for(
                lambda: [pid for pid, name in list_processes().items() if pid not in before and re.search(r"resolve|blackmagic|davinci", name, re.I)] or None,
                30,
            )
            new_resolve = found or []
        check("F10 abre el editor de vídeo (DaVinci Resolve)", ok and bool(new_resolve), f"{(r or {}).get('message', '')} · procesos nuevos: {[list_processes().get(p) for p in new_resolve]}")
        if new_resolve:
            time.sleep(2.0)
            after = list_processes()
            extra = [pid for pid, name in after.items() if pid not in before and re.search(r"resolve|blackmagic|davinci|fusion", name, re.I)]
            kill_pids(sorted(set(new_resolve) | set(extra)))

        # ------------------------------------------------------------------ 5
        out("\n5) F8 CAPTURA DE PANTALLA Y F9 SONIDO")
        shots_dir = Path(str(config.get_setting("paths", "screenshots", "") or paths.default_screenshots_dir()))
        paths.ensure_dir(shots_dir)
        before_files = {p.name for p in shots_dir.glob("*.png")}
        r = trigger("F8", 12)
        new_files = sorted(
            [p for p in shots_dir.glob("*.png") if p.name not in before_files], key=lambda p: p.stat().st_mtime
        )
        image_ok = False
        detail = (r or {}).get("message", "sin resultado")
        if new_files:
            try:
                from PIL import Image

                with Image.open(new_files[-1]) as im:
                    w, h = im.size
                    im.verify()
                image_ok = w >= 640 and h >= 480
                detail += f" · {new_files[-1].name} ({w}x{h})"
            except Exception as exc:
                detail += f" · archivo inválido: {exc}"
        check("F8 guarda una captura PNG válida", bool(r and r.get("ok")) and image_ok, detail)
        r = trigger("F9", 10)
        check("F9 reproduce el sonido personalizado", bool(r and r.get("ok")), (r or {}).get("message", ""))
        time.sleep(1.0)

        # ------------------------------------------------------------------ 6
        out("\n6) ACCIÓN DE TIPO COMANDO (F12 temporal)")
        import tempfile

        marker = Path(tempfile.gettempdir()) / "streamdeck_verify_command.txt"
        try:
            marker.unlink(missing_ok=True)
        except Exception:
            pass
        config.set_binding(
            "F12",
            {
                "type": "command",
                "label": "Prueba de comando",
                "command": f'cmd /c echo verificado> "{marker}"',
                "workdir": "",
            },
        )
        r = trigger("F12", 10)
        file_ok = wait_for(lambda: marker.exists() and "verificado" in marker.read_text(encoding="utf-8", errors="replace"), 5)
        check("Comando de Windows se ejecuta", bool(r and r.get("ok")) and bool(file_ok), f"{(r or {}).get('message', '')} · archivo: {marker.exists()}")
        config.clear_binding("F12")
        try:
            marker.unlink(missing_ok=True)
        except Exception:
            pass

        # ------------------------------------------------------------------ 7
        out("\n7) PERFILES Y PERSISTENCIA EN DISCO")
        temp_profile = "Perfil verificación"
        try:
            if temp_profile in config.profile_names():
                config.delete_profile(temp_profile)
        except Exception:
            pass
        created = config.create_profile(temp_profile, copy_from="Principal")
        config.set_active_profile(created)
        config.set_binding("F11", {"type": "command", "label": "Prueba perfil", "command": "echo perfil", "workdir": ""})
        disk = json.loads(paths.config_path().read_text(encoding="utf-8"))
        disk_profiles = disk.get("profiles", {})
        check(
            "Perfil nuevo creado, activo y guardado en config.json",
            disk.get("active_profile") == temp_profile
            and temp_profile in disk_profiles
            and disk_profiles[temp_profile]["bindings"].get("F11", {}).get("command") == "echo perfil",
            str(paths.config_path()),
        )
        reloaded = ConfigManager()
        check(
            "Configuración recuperada desde disco por una instancia nueva",
            reloaded.active_profile_name == temp_profile
            and reloaded.get_binding("F11", temp_profile) is not None,
            f"perfil activo en disco: {reloaded.active_profile_name}",
        )
        config.set_active_profile("Principal")
        config.delete_profile(temp_profile)
        check(
            "Perfil temporal eliminado y perfil Principal restaurado",
            config.active_profile_name == "Principal" and temp_profile not in config.profile_names(),
            ", ".join(config.profile_names()),
        )
        # Comprobar que no quedan restos de las pruebas en Principal.
        leftovers = [k for k in ("F11", "F12") if config.get_binding(k, "Principal")]
        check("Principal sin asignaciones temporales de la verificación", not leftovers, f"restos: {leftovers}")
        # Asegurar estado original del micrófono y escena.
        if obs_state.get("connected"):
            try:
                controller.obs.set_scene(scenes[0] if scenes else "Escena")
            except Exception:
                pass

        # ------------------------------------------------------------------ 8
        out("\n8) RECURSOS GRÁFICOS Y DE SONIDO")
        for label, path in (
            ("Icono de la aplicación", paths.icon_path()),
            ("Icono de bandeja", paths.icon_png_path()),
            ("Sonido predeterminado", paths.default_sounds_dir() / "notificacion.wav"),
        ):
            check(label + " presente", Path(path).is_file(), str(path))
    finally:
        controller.shutdown()

    total = len(REPORT)
    failed = [r for r in REPORT if not r["ok"]]
    out("\n" + "=" * 78)
    out(f"RESULTADO: {total - len(failed)}/{total} comprobaciones correctas")
    if failed:
        out("Fallos:")
        for item in failed:
            out(f"  - {item['name']}: {item['detail']}")
    out("=" * 78)
    report_path = paths.logs_dir() / "verification_report.json"
    try:
        paths.ensure_dir(report_path.parent)
        report_path.write_text(
            json.dumps({"timestamp": datetime.now().isoformat(timespec="seconds"), "total": total, "failed": len(failed), "checks": REPORT}, ensure_ascii=False, indent=2),
            encoding="utf-8",
        )
        out(f"Informe guardado en: {report_path}")
    except Exception as exc:
        out(f"No se pudo guardar el informe: {exc}")
    return 0 if not failed else 2


if __name__ == "__main__":
    raise SystemExit(main())
