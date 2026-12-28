use crossbeam_channel::unbounded;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::process::{Child, Command};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, SystemTime};

use crate::actions::{ActionResult, ActionRunner};
use crate::config::{self, Action, Config, DebouncedSaver, DeviceMode};
use crate::device_manager::{UniversalHidEvent, UniversalHidManager};
use crate::hid_listener::{HidEvent, HidListenerHandle};
use crate::logger;
use crate::obs_service::ObsHandle;
use crate::paths;
use crate::tray::{TrayAction, TrayHandle};

pub const SINGLE_INSTANCE_ADDR: &str = "127.0.0.1:47291";

/// Intenta avisar a un daemon existente para que abra la ventana de UI.
/// Devuelve true si ya había un daemon escuchando.
pub fn notify_existing_daemon() -> bool {
    if let Ok(mut stream) = TcpStream::connect_timeout(
        &SINGLE_INSTANCE_ADDR.parse().unwrap(),
        Duration::from_millis(250),
    ) {
        let _ = stream.write_all(b"SHOW\n");
        let _ = stream.flush();
        return true;
    }
    false
}

/// Modo daemon ultra-ligero (sin OpenGL/egui, ~5-10 MB RAM).
/// Mantiene activo WinUSB (CASUE), OBS WebSocket, motor de acciones e icono de bandeja.
/// Al pedir "Abrir panel" lanza `streamdeck-rs.exe --ui` bajo demanda y al cerrarlo
/// se libera el 100% de la RAM gráfica.
pub fn run_daemon(open_ui_immediately: bool, force_legacy: bool) {
    let listener = match TcpListener::bind(SINGLE_INSTANCE_ADDR) {
        Ok(l) => l,
        Err(_) => {
            // Ya hay un daemon corriendo; pedirle que abra la UI y salir.
            let _ = notify_existing_daemon();
            return;
        }
    };

    logger::info("daemon", "Iniciando modo daemon ultra-ligero (sin GPU/OpenGL)");

    let cfg_path = paths::config_path();
    let (initial_cfg, _) = Config::load_or_default(&cfg_path);
    let last_mtime: Arc<Mutex<Option<SystemTime>>> = Arc::new(Mutex::new(
        std::fs::metadata(&cfg_path).and_then(|m| m.modified()).ok(),
    ));
    let config_arc = Arc::new(Mutex::new(initial_cfg.clone()));
    let saver = DebouncedSaver::new(cfg_path.clone(), Duration::from_millis(300));

    let (noop_tx, noop_rx) = unbounded::<()>();
    let (hid_tx, hid_rx) = unbounded::<HidEvent>();
    let (action_tx, action_rx) = unbounded::<ActionResult>();
    let (tray_tx, tray_rx) = unbounded::<TrayAction>();
    let (ipc_tx, ipc_rx) = unbounded::<()>();

    // Drenar señales de repintado que el daemon no necesita
    thread::Builder::new()
        .name("daemon-drain".into())
        .spawn(move || {
            while noop_rx.recv().is_ok() {}
        })
        .ok();

    let use_legacy = force_legacy
        || matches!(initial_cfg.settings.universal_devices.mode, DeviceMode::Legacy);
    logger::info(
        "daemon",
        &format!(
            "Subsistema de teclados: {}",
            if use_legacy {
                "LEGACY (hid_listener.rs)"
            } else {
                "UNIVERSAL (device_manager.rs)"
            }
        ),
    );

    let obs = ObsHandle::start(initial_cfg.settings.obs.clone(), noop_tx.clone());
    let (uhid_tx, uhid_rx) = unbounded::<UniversalHidEvent>();
    let _legacy_hid = if use_legacy {
        Some(HidListenerHandle::start(
            initial_cfg.settings.device.clone(),
            hid_tx,
            noop_tx.clone(),
        ))
    } else {
        None
    };
    let univ_hid = if !use_legacy {
        Some(Arc::new(UniversalHidManager::start(
            initial_cfg.settings.universal_devices.clone(),
            initial_cfg.settings.device.clone(),
            uhid_tx,
            noop_tx.clone(),
        )))
    } else {
        None
    };
    let runner = ActionRunner::new(obs.clone(), action_tx, noop_tx.clone());
    let _tray = TrayHandle::new(tray_tx, noop_tx);

    // Servidor IPC para instancia única (cuando abren el acceso directo otra vez)
    thread::Builder::new()
        .name("daemon-ipc".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                let mut reader = BufReader::new(stream);
                let mut line = String::new();
                if reader.read_line(&mut line).is_ok() && line.trim().eq_ignore_ascii_case("SHOW") {
                    let _ = ipc_tx.send(());
                }
            }
        })
        .ok();

    // Watcher ligero de config.json (recarga cambios guardados desde --ui)
    let cfg_watch = Arc::clone(&config_arc);
    let mtime_watch = Arc::clone(&last_mtime);
    let obs_watch = obs.clone();
    let univ_watch = univ_hid.clone();
    let cfg_path_watch = cfg_path.clone();
    thread::Builder::new()
        .name("daemon-cfg-watch".into())
        .spawn(move || loop {
            thread::sleep(Duration::from_millis(800));
            let cur_mtime = std::fs::metadata(&cfg_path_watch).and_then(|m| m.modified()).ok();
            let changed = {
                let mut prev = mtime_watch.lock().unwrap();
                if cur_mtime.is_some() && cur_mtime != *prev {
                    *prev = cur_mtime;
                    true
                } else {
                    false
                }
            };
            if changed {
                let (new_cfg, warn) = Config::load_or_default(&cfg_path_watch);
                if warn.is_none() {
                    let (obs_changed, dev_changed) = {
                        let mut guard = cfg_watch.lock().unwrap();
                        let obs_diff = guard.settings.obs.host != new_cfg.settings.obs.host
                            || guard.settings.obs.port != new_cfg.settings.obs.port
                            || guard.settings.obs.password != new_cfg.settings.obs.password;
                        let dev_diff = guard.settings.universal_devices
                            != new_cfg.settings.universal_devices
                            || guard.settings.device.vendor_id != new_cfg.settings.device.vendor_id
                            || guard.settings.device.product_id != new_cfg.settings.device.product_id
                            || guard.settings.device.interface != new_cfg.settings.device.interface;
                        *guard = new_cfg.clone();
                        (obs_diff, dev_diff)
                    };
                    if obs_changed {
                        obs_watch.reconnect(new_cfg.settings.obs);
                    }
                    if dev_changed {
                        if let Some(ref mgr) = univ_watch {
                            mgr.update_config(
                                new_cfg.settings.universal_devices,
                                new_cfg.settings.device,
                            );
                            logger::info("daemon", "Asignación de teclados recargada en caliente");
                        }
                    }
                    logger::info("daemon", "Configuración recargada desde disco");
                }
            }
        })
        .ok();

    // Hilo de acciones HID (legacy + universal) + logs de resultado + carpeta/back local
    let cfg_hid = Arc::clone(&config_arc);
    let runner_hid = runner.clone();
    thread::Builder::new()
        .name("daemon-actions".into())
        .spawn(move || {
            let mut active_page = String::new();
            let dispatch_key = |active_page: &mut String, key: String, prof_override: Option<String>| {
                let (action, shots, sounds) = {
                    let cfg = cfg_hid.lock().unwrap();
                    let prof = prof_override
                        .filter(|p| cfg.profiles.contains_key(p))
                        .unwrap_or_else(|| cfg.active_profile.clone());
                    let a = cfg.get_binding(&prof, active_page, &key).cloned();
                    (a, cfg.settings.paths.screenshots.clone(), cfg.settings.paths.sounds.clone())
                };
                if let Some(act) = action {
                    match act {
                        Action::Folder { page, .. } => {
                            *active_page = page;
                        }
                        Action::Back { .. } => {
                            active_page.clear();
                        }
                        other => {
                            runner_hid.dispatch(key, other, shots, sounds);
                        }
                    }
                }
            };
            loop {
                crossbeam_channel::select! {
                    recv(hid_rx) -> ev => {
                        match ev {
                            Ok(HidEvent::KeyDown { key }) => {
                                dispatch_key(&mut active_page, key, None);
                            }
                            Ok(HidEvent::Status { connected, detail }) => {
                                logger::info("daemon", &format!("HID connected={connected}: {detail}"));
                            }
                            Ok(HidEvent::KeyUp { .. }) => {}
                            Err(_) => break,
                        }
                    }
                    recv(uhid_rx) -> ev => {
                        match ev {
                            Ok(UniversalHidEvent::KeyDown { device_id, key, profile_override }) => {
                                logger::info("daemon", &format!("KEY [{device_id}] -> {key}"));
                                dispatch_key(&mut active_page, key, profile_override);
                            }
                            Ok(UniversalHidEvent::Status { connected_count, total_assigned, detail }) => {
                                logger::info("daemon", &format!("HID-UNIV {connected_count}/{total_assigned}: {detail}"));
                            }
                            Ok(UniversalHidEvent::DevicesChanged { devices }) => {
                                logger::info("daemon", &format!("HID-UNIV dispositivos detectados: {}", devices.len()));
                            }
                            Ok(UniversalHidEvent::KeyUp { .. }) => {}
                            Err(_) => break,
                        }
                    }
                    recv(action_rx) -> res => {
                        if let Ok(r) = res {
                            logger::info("daemon", &format!("ACTION [{}] ok={}: {}", r.key, r.ok, r.message));
                        }
                    }
                }
            }
        })
        .ok();

    // Gestor de la ventana UI (--ui) bajo demanda
    let ui_child: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
    let spawn_ui = {
        let ui_child = Arc::clone(&ui_child);
        move || {
            let mut guard = ui_child.lock().unwrap();
            if let Some(ref mut child) = *guard {
                if let Ok(None) = child.try_wait() {
                    // Ya está abierta
                    return;
                }
            }
            if let Ok(exe) = std::env::current_exe() {
                match Command::new(exe).arg("--ui").spawn() {
                    Ok(child) => {
                        logger::info("daemon", "Ventana UI abierta bajo demanda (--ui)");
                        *guard = Some(child);
                    }
                    Err(e) => logger::error("daemon", &format!("No se pudo abrir UI: {e}")),
                }
            }
        }
    };

    if open_ui_immediately {
        spawn_ui();
    }

    // Hilo de eventos de bandeja + IPC
    let cfg_tray = Arc::clone(&config_arc);
    let mtime_tray = Arc::clone(&last_mtime);
    let obs_tray = obs.clone();
    let ui_child_quit = Arc::clone(&ui_child);
    thread::Builder::new()
        .name("daemon-ctrl".into())
        .spawn(move || loop {
            crossbeam_channel::select! {
                recv(ipc_rx) -> _ => {
                    spawn_ui();
                }
                recv(tray_rx) -> ev => {
                    match ev {
                        Ok(TrayAction::Show) => spawn_ui(),
                        Ok(TrayAction::NextProfile) => {
                            let (next, snapshot) = {
                                let mut cfg = cfg_tray.lock().unwrap();
                                let n = cfg.next_profile();
                                (n, cfg.clone())
                            };
                            if let Ok(()) = config::save_atomic(&paths::config_path(), &snapshot) {
                                *mtime_tray.lock().unwrap() = std::fs::metadata(paths::config_path()).and_then(|m| m.modified()).ok();
                            }
                            saver.schedule(snapshot);
                            logger::info("daemon", &format!("Perfil cambiado desde bandeja: {next}"));
                        }
                        Ok(TrayAction::Quit) => {
                            logger::info("daemon", "Saliendo del daemon…");
                            if let Some(mut c) = ui_child_quit.lock().unwrap().take() {
                                let _ = c.kill();
                            }
                            obs_tray.stop();
                            std::process::exit(0);
                        }
                        Err(_) => break,
                    }
                }
            }
        })
        .ok();

    // Bucle de mensajes nativo de Win32 (necesario para tray-icon en Windows, 0% CPU)
    run_win32_message_loop();
}

fn run_win32_message_loop() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GetMessageW, TranslateMessage, MSG,
    };
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
