use chrono::Local;
use crossbeam_channel::Receiver;
use eframe::egui::{self, Color32, CornerRadius, Margin, RichText, Stroke, Vec2};
use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::actions::{ActionResult, ActionRunner, PathValidator};
use crate::config::{Action, Config, DebouncedSaver, DeviceMode, DeviceRole, Profile, OBS_ACTIONS};
use crate::device_manager::{self, DetectedDevice, DriverBackend};
use crate::hid_listener::{HidEvent, HidListenerHandle};
use crate::i18n::{self, Language};
use crate::icon_cache::IconCache;
use crate::keycodes::{key_label, CATEGORY_ORDER, F1_TO_F12, KEYS};
use crate::logger;
use crate::obs_service::ObsHandle;
use crate::paths;
use crate::theme::{self, Palette, ThemeKind};
use crate::tray::{TrayAction, TrayHandle};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum NavTab {
    Keys,
    Settings,
    Logs,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum KeyFilter {
    F1F12,
    Assigned,
    All,
}

pub struct StreamDeckApp {
    config: Config,
    saver: DebouncedSaver,
    obs: ObsHandle,
    _hid: Option<HidListenerHandle>,
    _tray: Option<TrayHandle>,
    runner: ActionRunner,
    icons: IconCache,
    validator: PathValidator,

    hid_rx: Receiver<HidEvent>,
    action_rx: Receiver<ActionResult>,
    tray_rx: Receiver<TrayAction>,
    repaint_rx: Receiver<()>,

    hid_connected: bool,
    hid_detail: String,

    nav: NavTab,
    key_filter: KeyFilter,
    key_search: String,
    active_page: String,
    selected_key: String,
    clipboard_action: Option<Action>,

    pressed_flash: HashMap<String, Instant>,
    toast: Option<(String, bool, Instant)>,
    last_saved_label: String,
    startup_ms: f64,

    // Modales / edición temporal
    profile_modal: Option<ProfileModal>,
    folder_modal: Option<String>,
    obs_password_show: bool,
    log_cache: String,
    log_last_refresh: Instant,
    allow_close: bool,
    first_frame_logged: bool,
    start_instant: Instant,
    active_theme: ThemeKind,
    active_lang: Language,
    detected_devices: Vec<DetectedDevice>,
    devices_last_scan: Option<Instant>,
}

#[derive(Debug, Clone)]
enum ProfileModal {
    New { name: String },
    Rename { old: String, name: String },
}

impl StreamDeckApp {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        config: Config,
        saver: DebouncedSaver,
        obs: ObsHandle,
        hid: Option<HidListenerHandle>,
        tray: Option<TrayHandle>,
        runner: ActionRunner,
        icons: IconCache,
        hid_rx: Receiver<HidEvent>,
        action_rx: Receiver<ActionResult>,
        tray_rx: Receiver<TrayAction>,
        repaint_rx: Receiver<()>,
        start_instant: Instant,
        load_warning: Option<String>,
        close_on_x: bool,
    ) -> Self {
        let active_theme = ThemeKind::from_id(&config.settings.theme);
        let active_lang = Language::from_code(&config.settings.language);
        theme::apply_theme(&cc.egui_ctx, theme::palette(active_theme));
        let toast = load_warning.map(|w| (w, false, Instant::now() + Duration::from_secs(6)));
        let ui_only = hid.is_none();
        Self {
            config,
            saver,
            obs,
            _hid: hid,
            _tray: tray,
            runner,
            icons,
            validator: PathValidator::default(),
            hid_rx,
            action_rx,
            tray_rx,
            repaint_rx,
            hid_connected: ui_only,
            hid_detail: if ui_only {
                "Gestionado por el daemon en segundo plano (WinUSB)".into()
            } else {
                "Buscando teclado secundario…".into()
            },
            nav: NavTab::Keys,
            key_filter: KeyFilter::F1F12,
            key_search: String::new(),
            active_page: String::new(),
            selected_key: "F1".into(),
            clipboard_action: None,
            pressed_flash: HashMap::new(),
            toast,
            last_saved_label: "Listo".into(),
            startup_ms: 0.0,
            profile_modal: None,
            folder_modal: None,
            obs_password_show: false,
            log_cache: logger::tail_lines(250),
            log_last_refresh: Instant::now(),
            allow_close: close_on_x,
            first_frame_logged: false,
            start_instant,
            active_theme,
            active_lang,
            detected_devices: Vec::new(),
            devices_last_scan: None,
        }
    }

    fn pal(&self) -> Palette {
        theme::palette(self.active_theme)
    }

    fn t(&self) -> i18n::Strings {
        i18n::tr(self.active_lang)
    }

    fn set_language(&mut self, lang: Language) {
        if self.active_lang == lang {
            return;
        }
        self.active_lang = lang;
        self.config.settings.language = lang.code().to_string();
        self.flush_save();
        let msg = i18n::tr(lang).toast_lang_changed;
        self.show_toast(msg, true);
    }

    fn set_theme(&mut self, ctx: &egui::Context, kind: ThemeKind) {
        if self.active_theme == kind {
            return;
        }
        self.active_theme = kind;
        self.config.settings.theme = kind.id().to_string();
        theme::apply_theme(ctx, theme::palette(kind));
        self.mark_dirty();
        self.show_toast(format!("Tema: {}", kind.label()), true);
    }

    fn mark_dirty(&mut self) {
        self.saver.schedule(self.config.clone());
        self.last_saved_label = format!("Guardado {}", Local::now().format("%H:%M:%S"));
    }

    fn flush_save(&mut self) {
        self.saver.flush(self.config.clone());
        self.last_saved_label = format!("Guardado {}", Local::now().format("%H:%M:%S"));
    }

    fn show_toast(&mut self, msg: impl Into<String>, ok: bool) {
        self.toast = Some((msg.into(), ok, Instant::now() + Duration::from_secs(4)));
    }

    fn switch_profile(&mut self, name: &str) {
        self.nav = NavTab::Keys;
        if self.config.active_profile == name || !self.config.profiles.contains_key(name) {
            return;
        }
        let t0 = Instant::now();
        self.config.active_profile = name.to_string();
        self.active_page.clear();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        logger::info("ui", &format!("PERF profile_switch={ms:.2}ms (profile={name})"));
        self.mark_dirty();
    }

    fn trigger_key(&mut self, key: &str) {
        let profile = self.config.active_profile.clone();
        let page = self.active_page.clone();
        let Some(action) = self.config.get_binding(&profile, &page, key).cloned() else {
            return;
        };
        match action {
            Action::Folder { page: target, .. } => {
                if !target.is_empty() {
                    self.active_page = target;
                }
            }
            Action::Back { .. } => {
                self.active_page.clear();
            }
            other => {
                self.runner.dispatch(
                    key.to_string(),
                    other,
                    self.config.settings.paths.screenshots.clone(),
                    self.config.settings.paths.sounds.clone(),
                );
            }
        }
    }

    fn drain_events(&mut self, ctx: &egui::Context) {
        // Eventos HID
        while let Ok(ev) = self.hid_rx.try_recv() {
            match ev {
                HidEvent::Status { connected, detail } => {
                    self.hid_connected = connected;
                    self.hid_detail = detail;
                }
                HidEvent::KeyDown { key } => {
                    self.pressed_flash.insert(key.clone(), Instant::now());
                    self.trigger_key(&key);
                }
                HidEvent::KeyUp { .. } => {}
            }
        }

        // Resultados de acciones
        while let Ok(res) = self.action_rx.try_recv() {
            self.show_toast(format!("[{}] {}", res.key, res.message), res.ok);
        }

        // Eventos bandeja
        while let Ok(act) = self.tray_rx.try_recv() {
            match act {
                TrayAction::Show => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                TrayAction::NextProfile => {
                    let next = self.config.next_profile();
                    self.active_page.clear();
                    self.mark_dirty();
                    self.show_toast(format!("Perfil: {next}"), true);
                }
                TrayAction::Quit => {
                    self.flush_save();
                    self.obs.stop();
                    self.allow_close = true;
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }

        // Limpiar señales de repintado
        while self.repaint_rx.try_recv().is_ok() {}

        // Subir texturas de íconos decodificadas en background
        self.icons.poll_uploads(ctx);

        // Expirar flashes de teclas pulsadas
        self.pressed_flash.retain(|_, t| t.elapsed() < Duration::from_millis(320));
        if !self.pressed_flash.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(40));
        }

        // Expirar toast
        if let Some((_, _, until)) = &self.toast {
            if Instant::now() >= *until {
                self.toast = None;
            } else {
                ctx.request_repaint_after(Duration::from_millis(200));
            }
        }
    }

    fn render_sidebar(&mut self, ctx: &egui::Context) {
        egui::SidePanel::left("sidebar")
            .exact_width(228.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(self.pal().sidebar).inner_margin(Margin::same(14)))
            .show(ctx, |ui| {
                ui.add_space(2.0);
                ui.label(RichText::new("Stream Deck Casero").size(16.0).strong().color(self.pal().text));
                ui.label(
                    RichText::new(format!("Rust v{}  •  {:.0} ms", paths::APP_VERSION, self.startup_ms))
                        .size(11.0)
                        .color(self.pal().muted),
                );
                ui.add_space(12.0);

                // Estado hardware y OBS
                let t = self.t();
                let obs_status = self.obs.get_status();
                draw_status_pill(
                    ui, self.pal(),
                    self.hid_connected,
                    if self.hid_connected { t.status_kbd_ok } else { t.status_kbd_searching },
                    &self.hid_detail,
                );
                ui.add_space(6.0);
                draw_status_pill(
                    ui, self.pal(),
                    obs_status.connected,
                    if obs_status.connected { t.status_obs_ok } else { t.status_obs_off },
                    &obs_status.detail,
                );
                ui.add_space(14.0);

                // Navegación principal
                ui.label(RichText::new(t.nav_header).size(10.5).color(self.pal().muted_dark));
                ui.add_space(4.0);
                for (tab, label) in [
                    (NavTab::Keys, t.nav_keys),
                    (NavTab::Settings, t.nav_settings),
                    (NavTab::Logs, t.nav_logs),
                ] {
                    let active = self.nav == tab;
                    let fill = if active { self.pal().accent_soft } else { Color32::TRANSPARENT };
                    let stroke = if active { Stroke::new(1.0_f32, self.pal().accent) } else { Stroke::NONE };
                    let text_col = if active { self.pal().text } else { self.pal().text_soft };
                    let btn = egui::Button::new(RichText::new(label).size(13.0).color(text_col))
                        .fill(fill)
                        .stroke(stroke)
                        .min_size(Vec2::new(ui.available_width(), 32.0))
                        .corner_radius(CornerRadius::same(8));
                    if ui.add(btn).clicked() {
                        self.nav = tab;
                        if tab == NavTab::Logs {
                            self.log_cache = logger::tail_lines(250);
                            self.log_last_refresh = Instant::now();
                        }
                    }
                    ui.add_space(3.0);
                }

                ui.add_space(14.0);
                ui.label(RichText::new(t.profiles_header).size(10.5).color(self.pal().muted_dark));
                ui.add_space(4.0);

                let names = self.config.profile_names();
                let active_name = self.config.active_profile.clone();
                let mut switch_to = None;
                egui::ScrollArea::vertical().id_salt("profiles_scroll").max_height(260.0).show(ui, |ui| {
                    for name in &names {
                        let is_active = *name == active_name;
                        let count = self.config.profiles.get(name).map(|p| p.bindings.len()).unwrap_or(0);
                        let fill = if is_active { self.pal().accent } else { self.pal().card };
                        let btn = egui::Button::new(
                            RichText::new(format!("{name}  ({count})"))
                                .size(13.0)
                                .color(if is_active { Color32::WHITE } else { self.pal().text_soft }),
                        )
                        .fill(fill)
                        .stroke(Stroke::new(1.0_f32, if is_active { self.pal().accent } else { self.pal().border_soft }))
                        .min_size(Vec2::new(ui.available_width(), 30.0))
                        .corner_radius(CornerRadius::same(7));
                        if ui.add(btn).clicked() {
                            switch_to = Some(name.clone());
                        }
                        ui.add_space(3.0);
                    }
                });
                if let Some(target) = switch_to {
                    self.switch_profile(&target);
                }

                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(t.btn_new).clicked() {
                        self.profile_modal = Some(ProfileModal::New { name: String::new() });
                    }
                    if ui.button("Duplicar").clicked() {
                        let base = format!("{} (copia)", self.config.active_profile);
                        let mut cand = base.clone();
                        let mut n = 2;
                        while self.config.profiles.contains_key(&cand) {
                            cand = format!("{base} {n}");
                            n += 1;
                        }
                        if let Some(src) = self.config.profiles.get(&self.config.active_profile).cloned() {
                            self.config.profiles.insert(
                                cand.clone(),
                                Profile {
                                    name: cand.clone(),
                                    bindings: src.bindings,
                                    pages: src.pages,
                                },
                            );
                            self.config.active_profile = cand;
                            self.mark_dirty();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("Renombrar").clicked() {
                        self.profile_modal = Some(ProfileModal::Rename {
                            old: self.config.active_profile.clone(),
                            name: self.config.active_profile.clone(),
                        });
                    }
                    let can_del = self.config.profiles.len() > 1;
                    if ui.add_enabled(can_del, egui::Button::new("Eliminar")).clicked() {
                        let old = self.config.active_profile.clone();
                        self.config.profiles.remove(&old);
                        self.config.ensure_valid();
                        self.active_page.clear();
                        self.mark_dirty();
                        self.show_toast(format!("Perfil «{old}» eliminado"), true);
                    }
                });

                ui.horizontal(|ui| {
                    if ui.button("Exportar").clicked() {
                        let active = self.config.active_profile.clone();
                        if let Some(prof) = self.config.profiles.get(&active) {
                            if let Some(path) = rfd::FileDialog::new()
                                .set_file_name(&format!("{active}.json"))
                                .add_filter("JSON", &["json"])
                                .save_file()
                            {
                                match serde_json::to_string_pretty(prof)
                                    .map_err(|e| e.to_string())
                                    .and_then(|s| std::fs::write(&path, s).map_err(|e| e.to_string()))
                                {
                                    Ok(()) => self.show_toast(format!("Perfil «{active}» exportado"), true),
                                    Err(e) => self.show_toast(format!("Error exportando: {e}"), false),
                                }
                            }
                        }
                    }
                    if ui.button("Importar").clicked() {
                        if let Some(path) = rfd::FileDialog::new()
                            .add_filter("JSON", &["json"])
                            .pick_file()
                        {
                            match std::fs::read_to_string(&path)
                                .map_err(|e| e.to_string())
                                .and_then(|s| serde_json::from_str::<Profile>(s.trim_start_matches('\u{feff}')).map_err(|e| e.to_string()))
                            {
                                Ok(mut prof) => {
                                    let mut name = prof.name.trim().to_string();
                                    if name.is_empty() {
                                        name = "Importado".into();
                                    }
                                    let base = name.clone();
                                    let mut n = 2;
                                    while self.config.profiles.contains_key(&name) {
                                        name = format!("{base} ({n})");
                                        n += 1;
                                    }
                                    prof.name = name.clone();
                                    self.config.profiles.insert(name.clone(), prof);
                                    self.config.active_profile = name.clone();
                                    self.active_page.clear();
                                    self.mark_dirty();
                                    self.show_toast(format!("Perfil «{name}» importado"), true);
                                }
                                Err(e) => self.show_toast(format!("JSON inválido: {e}"), false),
                            }
                        }
                    }
                });

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    ui.label(RichText::new(&self.last_saved_label).size(11.0).color(self.pal().muted_dark));
                });
            });
    }

    fn render_keys_grid(&mut self, ui: &mut egui::Ui) {
        let profile_name = self.config.active_profile.clone();
        let active_page = self.active_page.clone();

        // Encabezado
        ui.horizontal(|ui| {
            ui.label(RichText::new(&profile_name).size(20.0).strong().color(self.pal().text));
            if !active_page.is_empty() {
                ui.label(RichText::new("/").size(18.0).color(self.pal().muted));
                let pg_name = self
                    .config
                    .profiles
                    .get(&profile_name)
                    .and_then(|p| p.pages.get(&active_page))
                    .map(|pg| pg.name.clone())
                    .unwrap_or_else(|| active_page.clone());
                ui.label(RichText::new(pg_name).size(16.0).color(self.pal().cyan));
                if ui.button("<- Inicio").clicked() {
                    self.active_page.clear();
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.selectable_label(self.key_filter == KeyFilter::All, "Todas").clicked() {
                    self.key_filter = KeyFilter::All;
                }
                if ui.selectable_label(self.key_filter == KeyFilter::Assigned, "Asignadas").clicked() {
                    self.key_filter = KeyFilter::Assigned;
                }
                if ui.selectable_label(self.key_filter == KeyFilter::F1F12, "F1–F12").clicked() {
                    self.key_filter = KeyFilter::F1F12;
                }
                if ui.button("+ Carpeta").clicked() {
                    self.folder_modal = Some(String::new());
                }
            });
        });
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Buscar:").size(12.0).color(self.pal().muted));
            ui.add(
                egui::TextEdit::singleline(&mut self.key_search)
                    .hint_text("Filtrar por tecla o acción…")
                    .desired_width(220.0),
            );
            if !self.key_search.is_empty() && ui.small_button("Limpiar").clicked() {
                self.key_search.clear();
            }
        });
        ui.add_space(8.0);

        // Barra de carpetas rápidas si existen
        let pages: Vec<(String, String)> = self
            .config
            .profiles
            .get(&profile_name)
            .map(|p| p.pages.iter().map(|(k, v)| (k.clone(), v.name.clone())).collect())
            .unwrap_or_default();
        if !pages.is_empty() {
            ui.horizontal_wrapped(|ui| {
                if ui.selectable_label(self.active_page.is_empty(), "Inicio").clicked() {
                    self.active_page.clear();
                }
                for (pid, pname) in &pages {
                    if ui.selectable_label(self.active_page == *pid, format!("Dir: {pname}")).clicked() {
                        self.active_page = pid.clone();
                    }
                }
            });
            ui.add_space(8.0);
        }

        let mut clicked_key: Option<String> = None;

        egui::ScrollArea::vertical().id_salt("grid_scroll").show(ui, |ui| {
            let ctx = ui.ctx().clone();
            match self.key_filter {
                KeyFilter::F1F12 => {
                    let q = self.key_search.trim().to_lowercase();
                    let cols = 4usize;
                    let card_w = ((ui.available_width() - 12.0 * (cols as f32 - 1.0)) / cols as f32).clamp(120.0, 210.0);
                    let card_h = 104.0;
                    let filtered: Vec<&str> = F1_TO_F12
                        .iter()
                        .copied()
                        .filter(|&k| {
                            if q.is_empty() {
                                return true;
                            }
                            let desc = self
                                .config
                                .get_binding(&profile_name, &active_page, k)
                                .map(|a| a.describe(40).to_lowercase())
                                .unwrap_or_default();
                            k.to_lowercase().contains(&q) || desc.contains(&q)
                        })
                        .collect();
                    egui::Grid::new("f_grid")
                        .spacing(Vec2::new(12.0, 12.0))
                        .show(ui, |ui| {
                            for (i, key) in filtered.iter().enumerate() {
                                if self.draw_key_card(ui, &ctx, key, Vec2::new(card_w, card_h)) {
                                    clicked_key = Some((*key).to_string());
                                }
                                if (i + 1) % cols == 0 {
                                    ui.end_row();
                                }
                            }
                        });
                }
                KeyFilter::Assigned => {
                    let q = self.key_search.trim().to_lowercase();
                    let cols = 4usize;
                    let card_w = ((ui.available_width() - 12.0 * (cols as f32 - 1.0)) / cols as f32).clamp(120.0, 210.0);
                    let card_h = 104.0;
                    let assigned: Vec<String> = KEYS
                        .iter()
                        .map(|k| k.name)
                        .filter(|&k| {
                            let Some(a) = self.config.get_binding(&profile_name, &active_page, k) else {
                                return false;
                            };
                            if q.is_empty() {
                                return true;
                            }
                            k.to_lowercase().contains(&q) || a.describe(40).to_lowercase().contains(&q)
                        })
                        .map(String::from)
                        .collect();
                    if assigned.is_empty() {
                        ui.label(RichText::new("No hay teclas asignadas que coincidan.").color(self.pal().muted));
                    } else {
                        egui::Grid::new("assigned_grid")
                            .spacing(Vec2::new(12.0, 12.0))
                            .show(ui, |ui| {
                                for (i, key) in assigned.iter().enumerate() {
                                    if self.draw_key_card(ui, &ctx, key, Vec2::new(card_w, card_h)) {
                                        clicked_key = Some(key.clone());
                                    }
                                    if (i + 1) % cols == 0 {
                                        ui.end_row();
                                    }
                                }
                            });
                    }
                }
                KeyFilter::All => {
                    let q = self.key_search.trim().to_lowercase();
                    for &cat in CATEGORY_ORDER {
                        let keys: Vec<&str> = KEYS
                            .iter()
                            .filter(|k| k.category == cat)
                            .map(|k| k.name)
                            .filter(|&k| {
                                if q.is_empty() {
                                    return true;
                                }
                                let desc = self
                                    .config
                                    .get_binding(&profile_name, &active_page, k)
                                    .map(|a| a.describe(40).to_lowercase())
                                    .unwrap_or_default();
                                k.to_lowercase().contains(&q) || desc.contains(&q)
                            })
                            .collect();
                        if keys.is_empty() {
                            continue;
                        }
                        ui.label(RichText::new(cat).size(13.0).strong().color(self.pal().muted));
                        ui.add_space(4.0);
                        let cols = 5usize;
                        let card_w = ((ui.available_width() - 8.0 * (cols as f32 - 1.0)) / cols as f32).clamp(96.0, 160.0);
                        egui::Grid::new(format!("cat_{cat}"))
                            .spacing(Vec2::new(8.0, 8.0))
                            .show(ui, |ui| {
                                for (i, &key) in keys.iter().enumerate() {
                                    if self.draw_key_card(ui, &ctx, key, Vec2::new(card_w, 72.0)) {
                                        clicked_key = Some(key.to_string());
                                    }
                                    if (i + 1) % cols == 0 {
                                        ui.end_row();
                                    }
                                }
                            });
                        ui.add_space(12.0);
                    }
                }
            }
        });

        if let Some(k) = clicked_key {
            self.selected_key = k;
        }
    }

    fn draw_key_card(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, key: &str, size: Vec2) -> bool {
        let p = self.pal();
        let profile = self.config.active_profile.clone();
        let page = self.active_page.clone();
        let action = self.config.get_binding(&profile, &page, key).cloned();
        let selected = self.selected_key == key;
        let flashed = self.pressed_flash.contains_key(key);

        let kind = action.as_ref().map(|a| a.kind()).unwrap_or("none");
        let badge_col = theme::type_color(kind);
        let badge_bg = theme::type_bg(kind, p.is_light);
        let validation_err = action.as_ref().and_then(|a| self.validator.validate_action(a));

        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
        let bg = if flashed {
            p.accent
        } else if selected {
            p.card_selected
        } else if resp.hovered() {
            p.card_hover
        } else {
            p.card
        };
        let border = if flashed {
            Stroke::new(2.0_f32, Color32::WHITE)
        } else if selected {
            Stroke::new(1.8_f32, p.accent)
        } else if validation_err.is_some() {
            Stroke::new(1.3_f32, p.amber)
        } else {
            Stroke::new(1.0_f32, p.border_soft)
        };

        let painter = ui.painter().with_clip_rect(rect);
        painter.rect_filled(rect, CornerRadius::same(10), bg);

        // Brillo vítreo tipo Frutiger Aero en la mitad superior de cada tarjeta
        if p.glossy && !flashed {
            let gloss_rect = egui::Rect::from_min_max(
                rect.min + Vec2::new(2.0_f32, 2.0_f32),
                egui::pos2(rect.max.x - 2.0_f32, rect.center().y - 2.0_f32),
            );
            painter.rect_filled(
                gloss_rect,
                CornerRadius { nw: 8, ne: 8, sw: 2, se: 2 },
                Color32::from_rgba_unmultiplied(255, 255, 255, 110),
            );
        }

        painter.rect_stroke(rect, CornerRadius::same(10), border, egui::StrokeKind::Inside);

        // Etiqueta tecla (arriba izq)
        painter.text(
            rect.min + Vec2::new(10.0_f32, 9.0_f32),
            egui::Align2::LEFT_TOP,
            key_label(key),
            egui::FontId::proportional(13.0_f32),
            if flashed { Color32::WHITE } else { p.text },
        );

        // Badge tipo (arriba der)
        let badge_rect = egui::Rect::from_min_size(
            egui::pos2(rect.max.x - 42.0_f32, rect.min.y + 8.0_f32),
            Vec2::new(34.0_f32, 18.0_f32),
        );
        painter.rect_filled(badge_rect, CornerRadius::same(5), badge_bg);
        painter.text(
            badge_rect.center(),
            egui::Align2::CENTER_CENTER,
            theme::type_glyph(kind),
            egui::FontId::proportional(9.5_f32),
            badge_col,
        );

        // Ícono personalizado asíncrono (si existe)
        let has_icon = action.as_ref().and_then(|a| a.icon_path()).is_some();
        if let Some(icon_path) = action.as_ref().and_then(|a| a.icon_path()) {
            let tex = self.icons.get_or_request(ctx, icon_path);
            let icon_rect = egui::Rect::from_min_size(
                egui::pos2(rect.min.x + 10.0_f32, rect.min.y + 30.0_f32),
                Vec2::new(24.0_f32, 24.0_f32),
            );
            painter.image(
                tex.id(),
                icon_rect,
                egui::Rect::from_min_max(egui::pos2(0.0_f32, 0.0_f32), egui::pos2(1.0_f32, 1.0_f32)),
                Color32::WHITE,
            );
        }

        // Descripción ajustada al ancho real de la tarjeta (nunca sobresale)
        let desc = action
            .as_ref()
            .map(|a| a.describe(60))
            .unwrap_or_else(|| "Sin asignar".into());
        let text_color = if flashed {
            Color32::WHITE
        } else if action.is_some() {
            p.text_soft
        } else {
            p.muted_dark
        };
        let max_text_w = (rect.width() - 20.0_f32).max(24.0_f32);
        let mut job = egui::text::LayoutJob::simple(
            desc,
            egui::FontId::proportional(if size.y >= 90.0_f32 { 11.8_f32 } else { 11.0_f32 }),
            text_color,
            max_text_w,
        );
        job.wrap.max_rows = if size.y >= 90.0_f32 { 2 } else { 1 };
        job.wrap.overflow_character = Some('…');
        job.wrap.break_anywhere = false;
        let galley = ctx.fonts(|f| f.layout_job(job));
        let min_y = if has_icon { rect.min.y + 57.0_f32 } else { rect.min.y + 34.0_f32 };
        let bottom_y = (rect.max.y - 10.0_f32 - galley.size().y).max(min_y);
        painter.galley(egui::pos2(rect.min.x + 10.0_f32, bottom_y), galley, text_color);

        if validation_err.is_some() {
            painter.circle_filled(egui::pos2(rect.max.x - 10.0_f32, rect.max.y - 10.0_f32), 4.5_f32, p.amber);
        }

        if let Some(err) = validation_err {
            resp.clone().on_hover_text(err);
        }

        resp.clicked()
    }

    fn render_editor(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("editor")
            .exact_width(305.0)
            .resizable(false)
            .frame(egui::Frame::new().fill(self.pal().editor).inner_margin(Margin::same(14)))
            .show(ctx, |ui| {
                let key = self.selected_key.clone();
                let profile = self.config.active_profile.clone();
                let page = self.active_page.clone();

                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Tecla {}", key_label(&key)))
                            .size(18.0)
                            .strong()
                            .color(self.pal().text),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Limpiar").clicked() {
                            self.config.set_binding(&profile, &page, &key, None);
                            self.mark_dirty();
                        }
                    });
                });
                ui.add_space(6.0);

                let mut action_opt = self.config.get_binding(&profile, &page, &key).cloned();
                let current_kind = action_opt.as_ref().map(|a| a.kind()).unwrap_or("none");
                let mut changed = false;

                // Selector de tipo
                ui.label(RichText::new("Tipo de acción").size(12.0).color(self.pal().muted));
                let mut new_kind = current_kind.to_string();
                egui::ComboBox::from_id_salt("action_type")
                    .selected_text(match current_kind {
                        "program" => "Programa",
                        "command" => "Comando",
                        "sound" => "Sonido",
                        "obs" => "OBS Studio",
                        "screenshot" => "Captura",
                        "url" => "Abrir URL",
                        "hotkey" => "Atajo de teclado",
                        "media" => "Multimedia / Volumen",
                        "text" => "Texto rápido",
                        "multi" => "Multi-Acción (macro)",
                        "folder" => "Carpeta",
                        "back" => "Volver",
                        _ => "Ninguna",
                    })
                    .width(ui.available_width())
                    .show_ui(ui, |ui| {
                        for (k, label) in [
                            ("none", "Ninguna"),
                            ("program", "Programa"),
                            ("command", "Comando"),
                            ("sound", "Sonido"),
                            ("obs", "OBS Studio"),
                            ("screenshot", "Captura"),
                            ("url", "Abrir URL"),
                            ("hotkey", "Atajo de teclado"),
                            ("media", "Multimedia / Volumen"),
                            ("text", "Texto rápido"),
                            ("multi", "Multi-Acción (macro)"),
                            ("folder", "Carpeta"),
                            ("back", "Volver"),
                        ] {
                            ui.selectable_value(&mut new_kind, k.to_string(), label);
                        }
                    });
                if new_kind != current_kind {
                    if new_kind == "none" {
                        action_opt = None;
                    } else {
                        action_opt = Some(Action::default_for_kind(&new_kind));
                    }
                    changed = true;
                }

                ui.add_space(10.0);

                let obs_status = self.obs.get_status();
                let page_options: Vec<(String, String)> = self
                    .config
                    .profiles
                    .get(&profile)
                    .map(|p| p.pages.iter().map(|(k, v)| (k.clone(), v.name.clone())).collect())
                    .unwrap_or_default();

                if let Some(ref mut act) = action_opt {
                    // Validación visual de ruta
                    if let Some(warn) = self.validator.validate_action(act) {
                        egui::Frame::new()
                            .fill(self.pal().amber_soft)
                            .stroke(Stroke::new(1.0_f32, self.pal().amber))
                            .corner_radius(CornerRadius::same(7))
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.label(RichText::new(warn).size(11.5).color(self.pal().amber));
                            });
                        ui.add_space(8.0);
                    }

                    ui.label(RichText::new("Nombre visible").size(12.0).color(self.pal().muted));
                    let mut lbl = act.label().to_string();
                    if ui.text_edit_singleline(&mut lbl).changed() {
                        act.set_label(lbl);
                        changed = true;
                    }
                    ui.add_space(8.0);

                    match act {
                        Action::Program { path, args, workdir, icon, .. } => {
                            ui.label(RichText::new("Programa / archivo").size(12.0).color(self.pal().muted));
                            ui.horizontal(|ui| {
                                if ui.add(egui::TextEdit::singleline(path).desired_width(205.0)).changed() {
                                    changed = true;
                                }
                                if ui.button("…").clicked() {
                                    if let Some(f) = rfd::FileDialog::new().pick_file() {
                                        *path = f.to_string_lossy().to_string();
                                        changed = true;
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            ui.label(RichText::new("Argumentos").size(12.0).color(self.pal().muted));
                            if ui.text_edit_singleline(args).changed() {
                                changed = true;
                            }
                            ui.add_space(6.0);
                            ui.label(RichText::new("Carpeta de trabajo").size(12.0).color(self.pal().muted));
                            if ui.text_edit_singleline(workdir).changed() {
                                changed = true;
                            }
                            changed |= edit_icon_row(ui, icon);
                        }
                        Action::Command { command, workdir, icon, .. } => {
                            ui.label(RichText::new("Comando (cmd.exe)").size(12.0).color(self.pal().muted));
                            if ui.text_edit_multiline(command).changed() {
                                changed = true;
                            }
                            ui.add_space(6.0);
                            ui.label(RichText::new("Carpeta de trabajo").size(12.0).color(self.pal().muted));
                            if ui.text_edit_singleline(workdir).changed() {
                                changed = true;
                            }
                            changed |= edit_icon_row(ui, icon);
                        }
                        Action::Sound { path, volume, icon, .. } => {
                            ui.label(RichText::new("Archivo de audio").size(12.0).color(self.pal().muted));
                            ui.horizontal(|ui| {
                                if ui.add(egui::TextEdit::singleline(path).desired_width(205.0)).changed() {
                                    changed = true;
                                }
                                if ui.button("…").clicked() {
                                    if let Some(f) = rfd::FileDialog::new()
                                        .add_filter("Audio", &["wav", "mp3", "ogg", "flac"])
                                        .pick_file()
                                    {
                                        *path = f.to_string_lossy().to_string();
                                        changed = true;
                                    }
                                }
                            });
                            ui.add_space(6.0);
                            ui.label(RichText::new(format!("Volumen: {:.0}%", *volume * 100.0)).size(12.0).color(self.pal().muted));
                            if ui.add(egui::Slider::new(volume, 0.0..=1.0).show_value(false)).changed() {
                                changed = true;
                            }
                            changed |= edit_icon_row(ui, icon);
                        }
                        Action::Obs { action, input, scene, source, icon, .. } => {
                            ui.label(RichText::new("Acción de OBS").size(12.0).color(self.pal().muted));
                            let sel_label = crate::config::obs_action_label(action).to_string();
                            egui::ComboBox::from_id_salt("obs_action_cb")
                                .selected_text(sel_label)
                                .width(ui.available_width())
                                .show_ui(ui, |ui| {
                                    for (id, label) in OBS_ACTIONS {
                                        if ui.selectable_value(action, id.to_string(), *label).changed() {
                                            changed = true;
                                        }
                                    }
                                });
                            ui.add_space(6.0);
                            if matches!(action.as_str(), "toggle_mic" | "mute_mic" | "unmute_mic") {
                                ui.label(RichText::new("Fuente de micrófono").size(12.0).color(self.pal().muted));
                                if ui.text_edit_singleline(input).changed() {
                                    changed = true;
                                }
                                if !obs_status.inputs.is_empty() {
                                    ui.horizontal_wrapped(|ui| {
                                        for inp in obs_status.inputs.iter().take(6) {
                                            if ui.small_button(inp).clicked() {
                                                *input = inp.clone();
                                                changed = true;
                                            }
                                        }
                                    });
                                }
                            }
                            if matches!(action.as_str(), "set_scene" | "toggle_source") {
                                ui.label(RichText::new("Escena").size(12.0).color(self.pal().muted));
                                if ui.text_edit_singleline(scene).changed() {
                                    changed = true;
                                }
                                if !obs_status.scenes.is_empty() {
                                    ui.horizontal_wrapped(|ui| {
                                        for sc in obs_status.scenes.iter().take(6) {
                                            if ui.small_button(sc).clicked() {
                                                *scene = sc.clone();
                                                changed = true;
                                            }
                                        }
                                    });
                                }
                            }
                            if action == "toggle_source" {
                                ui.add_space(6.0);
                                ui.label(RichText::new("Fuente").size(12.0).color(self.pal().muted));
                                if ui.text_edit_singleline(source).changed() {
                                    changed = true;
                                }
                            }
                            changed |= edit_icon_row(ui, icon);
                        }
                        Action::Screenshot { play_sound, icon, .. } => {
                            if ui.checkbox(play_sound, "Reproducir sonido de obturador").changed() {
                                changed = true;
                            }
                            changed |= edit_icon_row(ui, icon);
                        }
                        Action::Url { url, icon, .. } => {
                            ui.label(RichText::new("URL").size(12.0).color(self.pal().muted));
                            if ui.text_edit_singleline(url).changed() {
                                changed = true;
                            }
                            changed |= edit_icon_row(ui, icon);
                        }
                        Action::Folder { page: target, icon, .. } => {
                            ui.label(RichText::new("Carpeta destino").size(12.0).color(self.pal().muted));
                            egui::ComboBox::from_id_salt("folder_cb")
                                .selected_text(
                                    page_options
                                        .iter()
                                        .find(|(id, _)| id == target)
                                        .map(|(_, n)| n.as_str())
                                        .unwrap_or("Seleccionar…"),
                                )
                                .width(ui.available_width())
                                .show_ui(ui, |ui| {
                                    for (id, name) in &page_options {
                                        if ui.selectable_value(target, id.clone(), name).changed() {
                                            changed = true;
                                        }
                                    }
                                });
                            changed |= edit_icon_row(ui, icon);
                        }
                        Action::Back { icon, .. } => {
                            ui.label(RichText::new("Vuelve a la página Inicio del perfil.").size(12.0).color(self.pal().muted));
                            changed |= edit_icon_row(ui, icon);
                        }
                        Action::Hotkey { combo, icon, .. } => {
                            ui.label(RichText::new("Combinación de teclas").size(12.0).color(self.pal().muted));
                            if ui.text_edit_singleline(combo).changed() {
                                changed = true;
                            }
                            ui.add_space(4.0);
                            ui.horizontal_wrapped(|ui| {
                                for preset in ["Ctrl+C", "Ctrl+V", "Ctrl+Shift+M", "Win+Shift+S", "Alt+F4"] {
                                    if ui.small_button(preset).clicked() {
                                        *combo = preset.to_string();
                                        changed = true;
                                    }
                                }
                            });
                            changed |= edit_icon_row(ui, icon);
                        }
                        Action::Media { action, icon, .. } => {
                            ui.label(RichText::new("Control multimedia").size(12.0).color(self.pal().muted));
                            let cur = crate::config::media_action_label(action).to_string();
                            egui::ComboBox::from_id_salt("media_action_cb")
                                .selected_text(cur)
                                .width(ui.available_width())
                                .show_ui(ui, |ui| {
                                    for (id, label) in crate::config::MEDIA_ACTIONS {
                                        if ui.selectable_value(action, (*id).to_string(), *label).changed() {
                                            changed = true;
                                        }
                                    }
                                });
                            changed |= edit_icon_row(ui, icon);
                        }
                        Action::Text { content, press_enter, icon, .. } => {
                            ui.label(RichText::new("Texto a escribir (Unicode)").size(12.0).color(self.pal().muted));
                            if ui.text_edit_multiline(content).changed() {
                                changed = true;
                            }
                            if ui.checkbox(press_enter, "Pulsar Enter al finalizar").changed() {
                                changed = true;
                            }
                            changed |= edit_icon_row(ui, icon);
                        }
                        Action::Multi { delay_ms, steps, icon, .. } => {
                            ui.label(RichText::new(format!("Espera entre pasos: {delay_ms} ms")).size(12.0).color(self.pal().muted));
                            let mut d = *delay_ms as f32;
                            if ui.add(egui::Slider::new(&mut d, 0.0..=3000.0).show_value(false)).changed() {
                                *delay_ms = d as u64;
                                changed = true;
                            }
                            ui.add_space(4.0);
                            let mut remove_idx: Option<usize> = None;
                            for (i, step) in steps.iter().enumerate() {
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("{}. {}", i + 1, step.describe(20))).size(12.0).color(self.pal().text_soft));
                                    if ui.small_button("×").clicked() {
                                        remove_idx = Some(i);
                                    }
                                });
                            }
                            if let Some(i) = remove_idx {
                                steps.remove(i);
                                changed = true;
                            }
                            ui.add_space(4.0);
                            if ui.small_button("+ Pegar acción copiada como paso").clicked() {
                                if let Some(copied) = self.clipboard_action.clone() {
                                    if !matches!(copied, Action::Multi { .. }) {
                                        steps.push(copied);
                                        changed = true;
                                    }
                                }
                            }
                            changed |= edit_icon_row(ui, icon);
                        }
                    }

                    ui.add_space(14.0);
                    let test_btn = egui::Button::new(RichText::new("Probar acción").color(Color32::WHITE).strong())
                        .fill(self.pal().accent)
                        .min_size(Vec2::new(ui.available_width(), 34.0))
                        .corner_radius(CornerRadius::same(8));
                    if ui.add(test_btn).clicked() {
                        self.trigger_key(&key);
                    }
                } else {
                    ui.label(RichText::new("Esta tecla está libre. Elige un tipo de acción para asignarla.").size(12.5).color(self.pal().muted));
                }

                if changed {
                    self.config.set_binding(&profile, &page, &key, action_opt.clone());
                    self.mark_dirty();
                }

                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add_enabled(action_opt.is_some(), egui::Button::new("Copiar")).clicked() {
                        self.clipboard_action = action_opt.clone();
                        self.show_toast("Acción copiada", true);
                    }
                    if ui.add_enabled(self.clipboard_action.is_some(), egui::Button::new("Pegar")).clicked() {
                        if let Some(a) = self.clipboard_action.clone() {
                            self.config.set_binding(&profile, &page, &key, Some(a));
                            self.mark_dirty();
                            self.show_toast(format!("Pegada en {key}"), true);
                        }
                    }
                });
            });
    }

    fn render_settings(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let p = self.pal();
        ui.label(RichText::new("Ajustes").size(22.0).strong().color(p.text));
        ui.add_space(12.0);

        egui::ScrollArea::vertical().id_salt("settings_scroll").show(ui, |ui| {
            // Apariencia / Temas
            egui::Frame::new()
                .fill(p.card)
                .stroke(Stroke::new(1.0_f32, p.border_soft))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(14))
                .show(ui, |ui| {
                    ui.label(RichText::new("Apariencia / Tema").size(15.0).strong().color(p.text));
                    ui.add_space(8.0);
                    let mut picked: Option<ThemeKind> = None;
                    ui.horizontal_wrapped(|ui| {
                        for &(kind, _id, label) in ThemeKind::ALL {
                            let active = self.active_theme == kind;
                            let btn = egui::Button::new(
                                RichText::new(label)
                                    .size(12.5)
                                    .color(if active { Color32::WHITE } else { p.text }),
                            )
                            .fill(if active { p.accent } else { p.input })
                            .stroke(Stroke::new(1.0_f32, if active { p.accent } else { p.border }))
                            .corner_radius(CornerRadius::same(8));
                            if ui.add(btn).clicked() {
                                picked = Some(kind);
                            }
                        }
                    });
                    if let Some(k) = picked {
                        self.set_theme(ctx, k);
                    }
                });

            ui.add_space(12.0);

            // Idioma de la interfaz
            let t = self.t();
            egui::Frame::new()
                .fill(self.pal().card)
                .stroke(Stroke::new(1.0_f32, self.pal().border))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(t.language_title).size(15.0).strong().color(self.pal().text));
                    ui.label(RichText::new(t.language_hint).size(11.5).color(self.pal().muted));
                    ui.add_space(8.0);
                    let mut picked_lang: Option<Language> = None;
                    ui.horizontal_wrapped(|ui| {
                        for &lang in Language::ALL {
                            let active = self.active_lang == lang;
                            let btn = egui::Button::new(
                                RichText::new(lang.label())
                                    .size(12.5)
                                    .strong()
                                    .color(if active { Color32::WHITE } else { self.pal().text_soft }),
                            )
                            .fill(if active { self.pal().accent } else { self.pal().bg })
                            .stroke(Stroke::new(
                                1.0_f32,
                                if active { self.pal().accent } else { self.pal().border },
                            ))
                            .corner_radius(CornerRadius::same(8));
                            if ui.add(btn).clicked() {
                                picked_lang = Some(lang);
                            }
                        }
                    });
                    if let Some(lang) = picked_lang {
                        self.set_language(lang);
                    }
                });

            ui.add_space(12.0);

            // OBS Studio
            let t = self.t();
            egui::Frame::new().fill(self.pal().card).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(14)).show(ui, |ui| {
                ui.label(RichText::new(t.obs_title).size(15.0).strong().color(self.pal().text));
                ui.add_space(8.0);
                let mut changed = false;
                ui.horizontal(|ui| {
                    ui.label(t.obs_host);
                    changed |= ui.text_edit_singleline(&mut self.config.settings.obs.host).changed();
                    ui.label(t.obs_port);
                    let mut port_str = self.config.settings.obs.port.to_string();
                    if ui.add(egui::TextEdit::singleline(&mut port_str).desired_width(70.0)).changed() {
                        if let Ok(p) = port_str.parse::<u16>() {
                            self.config.settings.obs.port = p;
                            changed = true;
                        }
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.label(t.obs_password);
                    changed |= ui
                        .add(
                            egui::TextEdit::singleline(&mut self.config.settings.obs.password)
                                .password(!self.obs_password_show)
                                .desired_width(220.0),
                        )
                        .changed();
                    if ui.button(if self.obs_password_show { t.obs_hide } else { t.obs_show }).clicked() {
                        self.obs_password_show = !self.obs_password_show;
                    }
                });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if ui.button(t.obs_save_reconnect).clicked() {
                        self.flush_save();
                        self.obs.reconnect(self.config.settings.obs.clone());
                        self.show_toast("Reconectando con OBS…", true);
                    }
                    if ui.button(t.obs_refresh_scenes).clicked() {
                        self.obs.refresh_meta();
                    }
                });
                let st = self.obs.get_status();
                ui.add_space(6.0);
                ui.label(
                    RichText::new(format!(
                        "Estado: {} | Escenas: {} | Entradas: {}",
                        st.detail,
                        st.scenes.len(),
                        st.inputs.len()
                    ))
                    .size(12.0)
                    .color(if st.connected { self.pal().green } else { self.pal().muted }),
                );
                if changed {
                    self.mark_dirty();
                }
            });

            ui.add_space(12.0);

            // Carpetas
            egui::Frame::new().fill(self.pal().card).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(14)).show(ui, |ui| {
                ui.label(RichText::new(t.folders_title).size(15.0).strong().color(self.pal().text));
                ui.add_space(6.0);
                ui.label(t.folders_screenshots);
                ui.horizontal(|ui| {
                    if ui.add(egui::TextEdit::singleline(&mut self.config.settings.paths.screenshots).desired_width(420.0)).changed() {
                        self.mark_dirty();
                    }
                    if ui.button(t.folders_choose).clicked() {
                        if let Some(d) = rfd::FileDialog::new().pick_folder() {
                            self.config.settings.paths.screenshots = d.to_string_lossy().to_string();
                            self.mark_dirty();
                        }
                    }
                });
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button(t.folders_open_config).clicked() {
                        let _ = std::process::Command::new("explorer").arg(paths::config_dir()).spawn();
                    }
                    if ui.button(t.folders_open_logs).clicked() {
                        let _ = std::process::Command::new("explorer").arg(paths::logs_dir()).spawn();
                    }
                });
            });

            ui.add_space(12.0);

            // Gestor universal de teclados
            egui::Frame::new()
                .fill(self.pal().card)
                .stroke(Stroke::new(1.0_f32, self.pal().border))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());

                    // Encabezado
                    let t = self.t();
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(t.kbd_title)
                                    .size(16.0)
                                    .strong()
                                    .color(self.pal().text),
                            );
                            ui.label(
                                RichText::new(t.kbd_subtitle)
                                    .size(12.0)
                                    .color(self.pal().muted),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .add(
                                    egui::Button::new(
                                        RichText::new(t.kbd_refresh).size(12.5).strong(),
                                    )
                                    .corner_radius(CornerRadius::same(8)),
                                )
                                .clicked()
                            {
                                self.detected_devices = device_manager::enumerate_all_devices();
                                self.devices_last_scan = Some(Instant::now());
                                self.show_toast(
                                    format!("{} dispositivo(s) detectado(s)", self.detected_devices.len()),
                                    true,
                                );
                            }
                        });
                    });

                    // Auto-escaneo al abrir Ajustes o cada 4 segundos
                    let needs_scan = self
                        .devices_last_scan
                        .map(|t| t.elapsed() > Duration::from_secs(4))
                        .unwrap_or(true);
                    if needs_scan {
                        self.detected_devices = device_manager::enumerate_all_devices();
                        self.devices_last_scan = Some(Instant::now());
                    }

                    ui.add_space(10.0);

                    // Barra de modo (segmentada)
                    egui::Frame::new()
                        .fill(self.pal().bg)
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(t.kbd_mode)
                                        .size(12.0)
                                        .color(self.pal().muted),
                                );
                                ui.add_space(8.0);
                                let is_universal =
                                    self.config.settings.universal_devices.mode == DeviceMode::Universal;
                                if ui
                                    .selectable_label(is_universal, t.kbd_mode_universal)
                                    .clicked()
                                    && !is_universal
                                {
                                    self.config.settings.universal_devices.mode = DeviceMode::Universal;
                                    self.flush_save();
                                    self.show_toast(
                                        "Modo Universal guardado (reinicia el daemon si estaba en Legacy)",
                                        true,
                                    );
                                }
                                if ui
                                    .selectable_label(!is_universal, t.kbd_mode_legacy)
                                    .clicked()
                                    && is_universal
                                {
                                    self.config.settings.universal_devices.mode = DeviceMode::Legacy;
                                    self.flush_save();
                                    self.show_toast(
                                        "Modo Legacy guardado (reinicia el daemon para aplicar)",
                                        true,
                                    );
                                }
                            });
                        });

                    ui.add_space(12.0);

                    let profile_names: Vec<String> = self.config.profiles.keys().cloned().collect();
                    let mut changed_devices = false;

                    // Detectar qué VID:PID también están expuestos como teclado Windows HID
                    let hid_vid_pids: std::collections::BTreeSet<(u16, u16)> = self
                        .detected_devices
                        .iter()
                        .filter(|d| d.driver == DriverBackend::WindowsHid)
                        .map(|d| (d.vendor_id, d.product_id))
                        .collect();

                    let winusb_devs: Vec<DetectedDevice> = self
                        .detected_devices
                        .iter()
                        .filter(|d| d.driver == DriverBackend::WinUsb)
                        .cloned()
                        .collect();
                    let hid_devs: Vec<DetectedDevice> = self
                        .detected_devices
                        .iter()
                        .filter(|d| d.driver == DriverBackend::WindowsHid)
                        .cloned()
                        .collect();

                    if self.detected_devices.is_empty() {
                        ui.label(
                            RichText::new("No se detectaron teclados. Pulsa 'Detectar / Actualizar'.")
                                .color(self.pal().muted),
                        );
                    } else {
                        let groups = [
                            (
                                t.kbd_group_winusb,
                                t.kbd_group_winusb_sub,
                                winusb_devs,
                            ),
                            (
                                t.kbd_group_hid,
                                t.kbd_group_hid_sub,
                                hid_devs,
                            ),
                        ];

                        for (g_title, g_sub, group_devs) in groups {
                            if group_devs.is_empty() {
                                continue;
                            }
                            ui.label(
                                RichText::new(g_title)
                                    .size(12.5)
                                    .strong()
                                    .color(self.pal().text),
                            );
                            ui.label(
                                RichText::new(g_sub)
                                    .size(11.0)
                                    .color(self.pal().muted),
                            );
                            ui.add_space(6.0);

                            for dev in group_devs {
                                let is_primary = self
                                    .config
                                    .settings
                                    .universal_devices
                                    .primary_device_id
                                    .as_deref()
                                    == Some(dev.device_id.as_str());
                                let sec_idx = self
                                    .config
                                    .settings
                                    .universal_devices
                                    .secondary_devices
                                    .iter()
                                    .position(|s| s.device_id == dev.device_id);
                                let is_secondary = sec_idx.is_some();
                                let also_hid = dev.driver == DriverBackend::WinUsb
                                    && hid_vid_pids.contains(&(dev.vendor_id, dev.product_id));

                                let border_color = if is_secondary {
                                    self.pal().green
                                } else if is_primary {
                                    self.pal().accent
                                } else {
                                    self.pal().border
                                };
                                let badge_color = match dev.driver {
                                    DriverBackend::WinUsb => self.pal().green,
                                    DriverBackend::WindowsHid => self.pal().accent,
                                };
                                let badge_bg = Color32::from_rgba_unmultiplied(
                                    badge_color.r(),
                                    badge_color.g(),
                                    badge_color.b(),
                                    32,
                                );

                                egui::Frame::new()
                                    .fill(self.pal().bg)
                                    .stroke(Stroke::new(
                                        if is_primary || is_secondary { 1.5_f32 } else { 1.0_f32 },
                                        border_color,
                                    ))
                                    .corner_radius(CornerRadius::same(10))
                                    .inner_margin(Margin::symmetric(12, 10))
                                    .show(ui, |ui| {
                                        ui.set_width(ui.available_width());
                                        ui.horizontal(|ui| {
                                            // Columna izquierda: badge + nombre + metadatos limpios
                                            ui.vertical(|ui| {
                                                ui.horizontal(|ui| {
                                                    egui::Frame::new()
                                                        .fill(badge_bg)
                                                        .corner_radius(CornerRadius::same(5))
                                                        .inner_margin(Margin::symmetric(7, 2))
                                                        .show(ui, |ui| {
                                                            ui.label(
                                                                RichText::new(match dev.driver {
                                                                    DriverBackend::WinUsb => "WinUSB",
                                                                    DriverBackend::WindowsHid => "HID",
                                                                })
                                                                .size(10.5)
                                                                .strong()
                                                                .color(badge_color),
                                                            );
                                                        });
                                                    let clean_name = if dev.name.starts_with("Teclado HID ") {
                                                        format!("Teclado HID ({:04X}:{:04X})", dev.vendor_id, dev.product_id)
                                                    } else {
                                                        dev.name.clone()
                                                    };
                                                    ui.label(
                                                        RichText::new(clean_name)
                                                            .size(13.5)
                                                            .strong()
                                                            .color(self.pal().text),
                                                    );
                                                    if is_primary {
                                                        ui.label(
                                                            RichText::new(t.kbd_badge_primary)
                                                                .size(11.0)
                                                                .strong()
                                                                .color(self.pal().accent),
                                                        );
                                                    }
                                                    if is_secondary {
                                                        ui.label(
                                                            RichText::new(t.kbd_badge_deck)
                                                                .size(11.0)
                                                                .strong()
                                                                .color(self.pal().green),
                                                        );
                                                    }
                                                });
                                                ui.add_space(2.0);
                                                let mut meta = format!(
                                                    "VID {:04X} : PID {:04X}  ·  IF {}  ·  {}",
                                                    dev.vendor_id,
                                                    dev.product_id,
                                                    dev.interface,
                                                    dev.short_id()
                                                );
                                                if also_hid {
                                                    meta.push_str("  ·  También activo como HID normal");
                                                }
                                                ui.label(
                                                    RichText::new(meta)
                                                        .size(11.0)
                                                        .color(self.pal().muted),
                                                );
                                            });

                                            // Columna derecha: acciones alineadas
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                if dev.driver == DriverBackend::WinUsb {
                                                    if is_secondary {
                                                        if ui
                                                            .add(
                                                                egui::Button::new(
                                                                    RichText::new(t.kbd_remove_deck).size(12.0),
                                                                )
                                                                .corner_radius(CornerRadius::same(7)),
                                                            )
                                                            .clicked()
                                                        {
                                                            self.config
                                                                .settings
                                                                .universal_devices
                                                                .secondary_devices
                                                                .retain(|s| s.device_id != dev.device_id);
                                                            changed_devices = true;
                                                        }
                                                        if let Some(idx) = sec_idx {
                                                            let sec = &mut self
                                                                .config
                                                                .settings
                                                                .universal_devices
                                                                .secondary_devices[idx];
                                                            let cur_label = sec
                                                                .profile_override
                                                                .clone()
                                                                .unwrap_or_else(|| t.kbd_global_profile.into());
                                                            egui::ComboBox::from_id_salt(format!(
                                                                "dev_prof_{}",
                                                                dev.device_id
                                                            ))
                                                            .width(120.0)
                                                            .selected_text(cur_label)
                                                            .show_ui(ui, |ui| {
                                                                if ui
                                                                    .selectable_label(
                                                                        sec.profile_override.is_none(),
                                                                        t.kbd_global_profile,
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    sec.profile_override = None;
                                                                    changed_devices = true;
                                                                }
                                                                for p in &profile_names {
                                                                    let sel = sec
                                                                        .profile_override
                                                                        .as_deref()
                                                                        == Some(p.as_str());
                                                                    if ui
                                                                        .selectable_label(sel, p)
                                                                        .clicked()
                                                                    {
                                                                        sec.profile_override =
                                                                            Some(p.clone());
                                                                        changed_devices = true;
                                                                    }
                                                                }
                                                            });
                                                            if ui
                                                                .checkbox(&mut sec.enabled, t.kbd_active)
                                                                .changed()
                                                            {
                                                                changed_devices = true;
                                                            }
                                                        }
                                                    } else if ui
                                                        .add(
                                                            egui::Button::new(
                                                                RichText::new(t.kbd_use_deck)
                                                                    .size(12.0)
                                                                    .strong(),
                                                            )
                                                            .corner_radius(CornerRadius::same(7)),
                                                        )
                                                        .clicked()
                                                    {
                                                        if is_primary {
                                                            self.config
                                                                .settings
                                                                .universal_devices
                                                                .primary_device_id = None;
                                                        }
                                                        let assigned =
                                                            dev.to_assigned(DeviceRole::Secondary);
                                                        self.config
                                                            .settings
                                                            .universal_devices
                                                            .secondary_devices
                                                            .push(assigned);
                                                        changed_devices = true;
                                                    }
                                                }

                                                let prim_label = if is_primary {
                                                    t.kbd_remove_primary
                                                } else {
                                                    t.kbd_use_primary
                                                };
                                                if ui
                                                    .add(
                                                        egui::Button::new(
                                                            RichText::new(prim_label).size(12.0),
                                                        )
                                                        .corner_radius(CornerRadius::same(7)),
                                                    )
                                                    .clicked()
                                                {
                                                    if is_primary {
                                                        self.config
                                                            .settings
                                                            .universal_devices
                                                            .primary_device_id = None;
                                                    } else {
                                                        self.config
                                                            .settings
                                                            .universal_devices
                                                            .primary_device_id =
                                                            Some(dev.device_id.clone());
                                                        self.config
                                                            .settings
                                                            .universal_devices
                                                            .secondary_devices
                                                            .retain(|s| s.device_id != dev.device_id);
                                                    }
                                                    changed_devices = true;
                                                }
                                            });
                                        });
                                    });
                                ui.add_space(6.0);
                            }
                            ui.add_space(6.0);
                        }
                    }

                    if changed_devices {
                        self.flush_save();
                        self.show_toast(t.toast_kbd_saved, true);
                    }

                    ui.add_space(4.0);
                    let d = &self.config.settings.device;
                    ui.label(
                        RichText::new(format!(
                            "Respaldo legacy: {}  ·  VID {:04X}:PID {:04X}  ·  IF {}  ·  EP 0x{:02X}  ·  {}",
                            d.name, d.vendor_id, d.product_id, d.interface, d.endpoint, d.driver
                        ))
                        .size(10.5)
                        .color(self.pal().muted),
                    );
                });

            ui.add_space(12.0);

            if ui.button(t.btn_restore_profiles).clicked() {
                self.config.profiles = crate::config::build_default_profiles("Microfono");
                self.config.active_profile = "Principal".into();
                self.active_page.clear();
                self.flush_save();
                self.show_toast("Perfiles predeterminados restaurados", true);
            }
        });
    }

    fn render_logs(&mut self, ui: &mut egui::Ui) {
        let t = self.t();
        ui.horizontal(|ui| {
            ui.label(RichText::new(t.logs_title).size(22.0).strong().color(self.pal().text));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button(t.logs_open_folder).clicked() {
                    let _ = std::process::Command::new("explorer").arg(paths::logs_dir()).spawn();
                }
                if ui.button(t.logs_refresh).clicked() {
                    self.log_cache = logger::tail_lines(250);
                    self.log_last_refresh = Instant::now();
                }
            });
        });
        ui.add_space(8.0);
        if self.log_last_refresh.elapsed() > Duration::from_secs(5) {
            self.log_cache = logger::tail_lines(250);
            self.log_last_refresh = Instant::now();
        }
        egui::ScrollArea::vertical().id_salt("log_scroll").stick_to_bottom(true).show(ui, |ui| {
            ui.add(
                egui::TextEdit::multiline(&mut self.log_cache.clone())
                    .font(egui::TextStyle::Monospace)
                    .desired_width(ui.available_width())
                    .interactive(true),
            );
        });
    }

    fn render_modals(&mut self, ctx: &egui::Context) {
        if let Some(modal) = self.profile_modal.clone() {
            let mut close = false;
            match modal {
                ProfileModal::New { mut name } => {
                    egui::Window::new("Nuevo perfil")
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                        .show(ctx, |ui| {
                            ui.label("Nombre del perfil:");
                            ui.text_edit_singleline(&mut name);
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui.button("Crear").clicked() {
                                    let clean = name.trim().to_string();
                                    if !clean.is_empty() && !self.config.profiles.contains_key(&clean) {
                                        self.config.profiles.insert(
                                            clean.clone(),
                                            Profile {
                                                name: clean.clone(),
                                                bindings: Default::default(),
                                                pages: Default::default(),
                                            },
                                        );
                                        self.config.active_profile = clean;
                                        self.active_page.clear();
                                        self.mark_dirty();
                                    }
                                    close = true;
                                }
                                if ui.button("Cancelar").clicked() {
                                    close = true;
                                }
                            });
                        });
                    self.profile_modal = if close { None } else { Some(ProfileModal::New { name }) };
                }
                ProfileModal::Rename { old, mut name } => {
                    egui::Window::new("Renombrar perfil")
                        .collapsible(false)
                        .resizable(false)
                        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                        .show(ctx, |ui| {
                            ui.label("Nuevo nombre:");
                            ui.text_edit_singleline(&mut name);
                            ui.add_space(8.0);
                            ui.horizontal(|ui| {
                                if ui.button("Guardar").clicked() {
                                    let clean = name.trim().to_string();
                                    if !clean.is_empty() && clean != old && !self.config.profiles.contains_key(&clean) {
                                        if let Some(mut p) = self.config.profiles.remove(&old) {
                                            p.name = clean.clone();
                                            self.config.profiles.insert(clean.clone(), p);
                                            if self.config.active_profile == old {
                                                self.config.active_profile = clean;
                                            }
                                            self.mark_dirty();
                                        }
                                    }
                                    close = true;
                                }
                                if ui.button("Cancelar").clicked() {
                                    close = true;
                                }
                            });
                        });
                    self.profile_modal = if close { None } else { Some(ProfileModal::Rename { old, name }) };
                }
            }
        }

        if let Some(mut name) = self.folder_modal.clone() {
            let mut close = false;
            egui::Window::new("Nueva carpeta")
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.label("Nombre de la carpeta:");
                    ui.text_edit_singleline(&mut name);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button("Crear").clicked() {
                            let clean = name.trim().to_string();
                            if !clean.is_empty() {
                                let slug: String = clean
                                    .to_lowercase()
                                    .chars()
                                    .map(|c| if c.is_alphanumeric() { c } else { '_' })
                                    .collect();
                                let pid = slug.trim_matches('_').to_string();
                                let pid = if pid.is_empty() { "carpeta".into() } else { pid };
                                if let Some(prof) = self.config.profiles.get_mut(&self.config.active_profile) {
                                    let mut bindings = std::collections::BTreeMap::new();
                                    bindings.insert("F1".into(), Action::Back { label: "Volver".into(), icon: None });
                                    prof.pages.insert(pid.clone(), crate::config::Page { name: clean, bindings });
                                    self.active_page = pid;
                                    self.mark_dirty();
                                }
                            }
                            close = true;
                        }
                        if ui.button("Cancelar").clicked() {
                            close = true;
                        }
                    });
                });
            self.folder_modal = if close { None } else { Some(name) };
        }
    }
}

impl eframe::App for StreamDeckApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if !self.first_frame_logged {
            self.first_frame_logged = true;
            self.startup_ms = self.start_instant.elapsed().as_secs_f64() * 1000.0;
            logger::info("ui", &format!("PERF ui_startup={:.1}ms", self.startup_ms));
        }

        // Cerrar con la X oculta a la bandeja (igual que la app Python)
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_close {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
        }

        self.drain_events(ctx);
        self.render_sidebar(ctx);

        if self.nav == NavTab::Keys {
            self.render_editor(ctx);
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(self.pal().bg).inner_margin(Margin::same(16)))
            .show(ctx, |ui| {
                // Fondo degradado cielo -> aqua para Frutiger Aero / Cyberpunk
                let p = self.pal();
                if p.bg != p.bg_bottom {
                    let rect = ui.max_rect().expand(16.0_f32);
                    let mut mesh = egui::Mesh::default();
                    mesh.colored_vertex(rect.left_top(), p.bg);
                    mesh.colored_vertex(rect.right_top(), p.bg);
                    mesh.colored_vertex(rect.right_bottom(), p.bg_bottom);
                    mesh.colored_vertex(rect.left_bottom(), p.bg_bottom);
                    mesh.add_triangle(0, 1, 2);
                    mesh.add_triangle(0, 2, 3);
                    ui.painter().add(egui::Shape::mesh(mesh));
                }
                match self.nav {
                    NavTab::Keys => self.render_keys_grid(ui),
                    NavTab::Settings => self.render_settings(ctx, ui),
                    NavTab::Logs => self.render_logs(ui),
                }
            });

        // Toast flotante
        if let Some((msg, ok, _)) = &self.toast {
            egui::Area::new(egui::Id::new("toast"))
                .anchor(egui::Align2::CENTER_BOTTOM, Vec2::new(0.0, -18.0))
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(if *ok { self.pal().green_soft } else { self.pal().red_soft })
                        .stroke(Stroke::new(1.0_f32, if *ok { self.pal().green } else { self.pal().red }))
                        .corner_radius(CornerRadius::same(8))
                        .inner_margin(Margin::symmetric(14, 8))
                        .show(ui, |ui| {
                            ui.label(RichText::new(msg).size(12.5).color(self.pal().text));
                        });
                });
        }

        self.render_modals(ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.flush_save();
        self.obs.stop();
    }
}

fn draw_status_pill(ui: &mut egui::Ui, p: Palette, ok: bool, title: &str, tooltip: &str) {
    let col = if ok { p.green } else { p.amber };
    let bg = if ok { p.green_soft } else { p.amber_soft };
    let resp = egui::Frame::new()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, col))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), egui::Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.0, col);
                ui.label(RichText::new(title).size(12.0).color(p.text));
            });
        })
        .response;
    if !tooltip.is_empty() {
        resp.on_hover_text(tooltip);
    }
}

fn edit_icon_row(ui: &mut egui::Ui, icon: &mut Option<String>) -> bool {
    let mut changed = false;
    ui.add_space(6.0);
    ui.label(RichText::new("Ícono personalizado (opcional)").size(12.0));
    let mut val = icon.clone().unwrap_or_default();
    ui.horizontal(|ui| {
        if ui.add(egui::TextEdit::singleline(&mut val).desired_width(205.0)).changed() {
            *icon = if val.trim().is_empty() { None } else { Some(val) };
            changed = true;
        }
        if ui.button("…").clicked() {
            if let Some(f) = rfd::FileDialog::new()
                .add_filter("Imagen", &["png", "ico"])
                .pick_file()
            {
                *icon = Some(f.to_string_lossy().to_string());
                changed = true;
            }
        }
    });
    changed
}
