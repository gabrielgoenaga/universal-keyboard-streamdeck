#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod actions;
mod config;
mod daemon;
mod device_manager;
mod hid_listener;
mod i18n;
mod icon_cache;
mod keycodes;
mod logger;
mod obs_service;
mod paths;
mod theme;
mod tray;
mod ui;

use crossbeam_channel::unbounded;
use eframe::egui;
use std::time::{Duration, Instant};

use crate::actions::ActionRunner;
use crate::config::{Config, DebouncedSaver};
use crate::hid_listener::HidListenerHandle;
use crate::icon_cache::IconCache;
use crate::obs_service::ObsHandle;
use crate::tray::TrayHandle;
use crate::ui::StreamDeckApp;

fn load_window_icon() -> Option<egui::IconData> {
    let img = image::open(paths::icon_png_path()).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width: w,
        height: h,
    })
}

fn run_ui_process(standalone_hid: bool) -> eframe::Result<()> {
    let start_instant = Instant::now();
    logger::init();

    let t_cfg = Instant::now();
    let cfg_path = paths::config_path();
    let (cfg, warning) = Config::load_or_default(&cfg_path);
    logger::info(
        "config",
        &format!(
            "PERF config_load={:.2}ms (profiles={}, ui_only={})",
            t_cfg.elapsed().as_secs_f64() * 1000.0,
            cfg.profiles.len(),
            !standalone_hid
        ),
    );

    let (repaint_tx, repaint_rx) = unbounded::<()>();
    let (hid_tx, hid_rx) = unbounded();
    let (action_tx, action_rx) = unbounded();
    let (tray_tx, tray_rx) = unbounded();

    let saver = DebouncedSaver::new(cfg_path, Duration::from_millis(350));
    let obs = ObsHandle::start(cfg.settings.obs.clone(), repaint_tx.clone());
    // En modo --ui (lanzado por daemon), NO abrimos WinUSB ni bandeja para evitar conflictos.
    let hid = if standalone_hid {
        Some(HidListenerHandle::start(cfg.settings.device.clone(), hid_tx, repaint_tx.clone()))
    } else {
        None
    };
    let tray = if standalone_hid {
        Some(TrayHandle::new(tray_tx, repaint_tx.clone()))
    } else {
        None
    };
    let runner = ActionRunner::new(obs.clone(), action_tx, repaint_tx.clone());
    let icons = IconCache::new(repaint_tx);

    let mut viewport = egui::ViewportBuilder::default()
        .with_title(paths::APP_DISPLAY_NAME)
        .with_inner_size([1160.0, 680.0])
        .with_min_inner_size([920.0, 560.0]);
    if let Some(ic) = load_window_icon() {
        viewport = viewport.with_icon(ic);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    let close_on_x = !standalone_hid;

    eframe::run_native(
        paths::APP_DISPLAY_NAME,
        options,
        Box::new(move |cc| {
            Ok(Box::new(StreamDeckApp::new(
                cc,
                cfg,
                saver,
                obs,
                hid,
                tray,
                runner,
                icons,
                hid_rx,
                action_rx,
                tray_rx,
                repaint_rx,
                start_instant,
                warning,
                close_on_x,
            )))
        }),
    )
}

fn main() -> eframe::Result<()> {
    logger::init();
    let args: Vec<String> = std::env::args().collect();
    let has = |flag: &str| args.iter().any(|a| a == flag);

    if has("--list-devices") {
        // Diagnóstico rápido en consola/log: lista todos los teclados detectados.
        let devices = device_manager::enumerate_all_devices();
        println!("Dispositivos detectados: {}", devices.len());
        for d in &devices {
            println!("  [{}] {} | id={}", d.driver.as_str(), d.display_label(), d.device_id);
        }
        logger::info("cli", &format!("--list-devices encontró {} dispositivo(s)", devices.len()));
        return Ok(());
    }

    let force_legacy = has("--legacy-hid");

    if has("--ui") {
        // Ventana de configuración bajo demanda (sin WinUSB ni bandeja duplicada).
        return run_ui_process(false);
    }
    if has("--standalone") {
        // Modo todo-en-uno legacy (ventana + WinUSB + bandeja en un solo proceso).
        return run_ui_process(true);
    }
    if has("--tray") || has("--daemon") {
        // Arranque silencioso en bandeja (sin ventana GPU).
        daemon::run_daemon(false, force_legacy);
        return Ok(());
    }

    // Arranque por defecto: si ya hay un daemon, pedirle que abra la UI;
    // si no, arrancar daemon ultra-ligero y abrir la UI bajo demanda.
    if daemon::notify_existing_daemon() {
        return Ok(());
    }
    daemon::run_daemon(true, force_legacy);
    Ok(())
}
