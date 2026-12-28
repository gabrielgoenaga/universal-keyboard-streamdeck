use chrono::Local;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::time::{Duration, Instant};

use crate::paths;

pub const CONFIG_VERSION: u32 = 1;

pub const OBS_ACTIONS: &[(&str, &str)] = &[
    ("start_recording", "Iniciar grabación"),
    ("stop_recording", "Detener grabación"),
    ("toggle_recording", "Iniciar / detener grabación"),
    ("toggle_pause", "Pausar / reanudar grabación"),
    ("toggle_mic", "Silenciar / activar micrófono"),
    ("mute_mic", "Silenciar micrófono"),
    ("unmute_mic", "Activar micrófono"),
    ("next_scene", "Cambiar a la siguiente escena"),
    ("prev_scene", "Cambiar a la escena anterior"),
    ("set_scene", "Ir a una escena concreta"),
    ("toggle_source", "Mostrar / ocultar una fuente"),
    ("start_stream", "Iniciar transmisión"),
    ("stop_stream", "Detener transmisión"),
    ("toggle_stream", "Iniciar / detener transmisión"),
    ("save_replay_buffer", "Guardar repetición"),
    ("toggle_replay_buffer", "Iniciar / detener búfer de repetición"),
];

pub const MEDIA_ACTIONS: &[(&str, &str)] = &[
    ("play_pause", "Reproducir / Pausar"),
    ("next", "Siguiente pista"),
    ("prev", "Pista anterior"),
    ("stop", "Detener reproducción"),
    ("vol_up", "Subir volumen del sistema"),
    ("vol_down", "Bajar volumen del sistema"),
    ("mute", "Silenciar sistema (Mute)"),
];

pub fn media_action_label(id: &str) -> &str {
    MEDIA_ACTIONS
        .iter()
        .find(|(k, _)| *k == id)
        .map(|(_, v)| *v)
        .unwrap_or("Multimedia")
}

pub fn obs_action_label(id: &str) -> &str {
    OBS_ACTIONS
        .iter()
        .find(|(k, _)| *k == id)
        .map(|(_, v)| *v)
        .unwrap_or("Acción de OBS")
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_version")]
    pub version: u32,
    #[serde(default = "default_active_profile")]
    pub active_profile: String,
    #[serde(default)]
    pub settings: Settings,
    #[serde(default)]
    pub profiles: BTreeMap<String, Profile>,
}

fn default_version() -> u32 {
    CONFIG_VERSION
}

fn default_active_profile() -> String {
    "Principal".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub device: DeviceSettings,
    #[serde(default)]
    pub universal_devices: UniversalDeviceSettings,
    #[serde(default)]
    pub obs: ObsSettings,
    #[serde(default)]
    pub paths: PathsSettings,
    #[serde(default)]
    pub behavior: BehaviorSettings,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_language")]
    pub language: String,
}

fn default_theme() -> String {
    "dark".to_string()
}

fn default_language() -> String {
    "es".to_string()
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            device: DeviceSettings::default(),
            universal_devices: UniversalDeviceSettings::default(),
            obs: ObsSettings::default(),
            paths: PathsSettings::default(),
            behavior: BehaviorSettings::default(),
            theme: default_theme(),
            language: default_language(),
        }
    }
}

/// Modo del subsistema de teclados.
/// Permite volver al listener legacy (`hid_listener.rs`) en cualquier momento.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DeviceMode {
    #[default]
    Universal,
    Legacy,
}

/// Rol asignado a un teclado físico.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum DeviceRole {
    /// Teclado normal para escribir (no se intercepta).
    Primary,
    /// Teclado que actúa como Stream Deck.
    #[default]
    Secondary,
    /// Ignorado por la aplicación.
    Ignored,
}

/// Configuración persistente de un dispositivo asignado.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssignedDevice {
    pub device_id: String,
    pub vendor_id: u16,
    pub product_id: u16,
    #[serde(default)]
    pub interface: u8,
    #[serde(default = "default_ep")]
    pub endpoint: u8,
    #[serde(default = "default_report_size")]
    pub report_size: usize,
    #[serde(default)]
    pub serial_number: String,
    #[serde(default)]
    pub port_chain: String,
    #[serde(default)]
    pub device_path: String,
    #[serde(default)]
    pub name: String,
    #[serde(default = "default_driver")]
    pub driver: String,
    #[serde(default)]
    pub role: DeviceRole,
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Permite asignar un perfil específico a un teclado secundario adicional.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile_override: Option<String>,
}

/// Configuración universal multi-teclado (retrocompatible con config.json previo).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UniversalDeviceSettings {
    #[serde(default)]
    pub mode: DeviceMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_device_id: Option<String>,
    #[serde(default)]
    pub secondary_devices: Vec<AssignedDevice>,
    #[serde(default = "default_hotplug_ms")]
    pub poll_hotplug_ms: u64,
}

fn default_hotplug_ms() -> u64 {
    2000
}

impl Default for UniversalDeviceSettings {
    fn default() -> Self {
        Self {
            mode: DeviceMode::Universal,
            primary_device_id: None,
            secondary_devices: Vec::new(),
            poll_hotplug_ms: default_hotplug_ms(),
        }
    }
}

impl UniversalDeviceSettings {
    /// Si aún no hay dispositivos secundarios configurados en modo universal,
    /// genera la entrada inicial a partir del `DeviceSettings` legacy sin modificarlo.
    pub fn effective_secondary_devices(&self, legacy: &DeviceSettings) -> Vec<AssignedDevice> {
        if !self.secondary_devices.is_empty() {
            return self.secondary_devices.clone();
        }
        vec![AssignedDevice {
            device_id: format!(
                "legacy:{:04X}:{:04X}:i{}",
                legacy.vendor_id, legacy.product_id, legacy.interface
            ),
            vendor_id: legacy.vendor_id,
            product_id: legacy.product_id,
            interface: legacy.interface,
            endpoint: legacy.endpoint,
            report_size: legacy.report_size,
            serial_number: String::new(),
            port_chain: String::new(),
            device_path: String::new(),
            name: legacy.name.clone(),
            driver: legacy.driver.clone(),
            role: DeviceRole::Secondary,
            enabled: true,
            profile_override: None,
        }]
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeviceSettings {
    #[serde(default = "default_vid")]
    pub vendor_id: u16,
    #[serde(default = "default_pid")]
    pub product_id: u16,
    #[serde(default)]
    pub interface: u8,
    #[serde(default = "default_ep")]
    pub endpoint: u8,
    #[serde(default = "default_report_size")]
    pub report_size: usize,
    #[serde(default = "default_dev_name")]
    pub name: String,
    #[serde(default = "default_driver")]
    pub driver: String,
}

fn default_vid() -> u16 { 0x2A7A }
fn default_pid() -> u16 { 0x6A23 }
fn default_ep() -> u8 { 0x81 }
fn default_report_size() -> usize { 8 }
fn default_dev_name() -> String { "CASUE USB KB".to_string() }
fn default_driver() -> String { "WinUSB".to_string() }

impl Default for DeviceSettings {
    fn default() -> Self {
        Self {
            vendor_id: default_vid(),
            product_id: default_pid(),
            interface: 0,
            endpoint: default_ep(),
            report_size: default_report_size(),
            name: default_dev_name(),
            driver: default_driver(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ObsSettings {
    #[serde(default = "default_host")]
    pub host: String,
    #[serde(default = "default_port")]
    pub port: u16,
    #[serde(default)]
    pub password: String,
}

fn default_host() -> String { "127.0.0.1".to_string() }
fn default_port() -> u16 { 4455 }

impl Default for ObsSettings {
    fn default() -> Self {
        let mut s = Self {
            host: default_host(),
            port: default_port(),
            password: String::new(),
        };
        if let Ok(raw) = fs::read_to_string(paths::obs_websocket_config_path()) {
            let trimmed = raw.trim_start_matches('\u{feff}');
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
                if let Some(p) = v.get("server_port").and_then(|x| x.as_u64()) {
                    s.port = p as u16;
                }
                if let Some(pw) = v.get("server_password").and_then(|x| x.as_str()) {
                    s.password = pw.to_string();
                }
            }
        }
        s
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PathsSettings {
    #[serde(default = "default_screenshots")]
    pub screenshots: String,
    #[serde(default = "default_sounds")]
    pub sounds: String,
}

fn default_screenshots() -> String {
    paths::default_screenshots_dir().to_string_lossy().to_string()
}

fn default_sounds() -> String {
    paths::default_sounds_dir().to_string_lossy().to_string()
}

impl Default for PathsSettings {
    fn default() -> Self {
        Self {
            screenshots: default_screenshots(),
            sounds: default_sounds(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BehaviorSettings {
    #[serde(default = "default_true")]
    pub notify_on_action_error: bool,
    #[serde(default)]
    pub notify_on_start: bool,
}

fn default_true() -> bool { true }

impl Default for BehaviorSettings {
    fn default() -> Self {
        Self {
            notify_on_action_error: true,
            notify_on_start: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    #[serde(default)]
    pub bindings: BTreeMap<String, Action>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub pages: BTreeMap<String, Page>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Page {
    pub name: String,
    #[serde(default)]
    pub bindings: BTreeMap<String, Action>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum Action {
    Program {
        #[serde(default)]
        label: String,
        #[serde(default)]
        path: String,
        #[serde(default)]
        args: String,
        #[serde(default)]
        workdir: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
    Command {
        #[serde(default)]
        label: String,
        #[serde(default)]
        command: String,
        #[serde(default)]
        workdir: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
    Sound {
        #[serde(default)]
        label: String,
        #[serde(default)]
        path: String,
        #[serde(default = "default_volume")]
        volume: f32,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
    Obs {
        #[serde(default)]
        label: String,
        #[serde(default = "default_obs_action")]
        action: String,
        #[serde(default)]
        input: String,
        #[serde(default)]
        scene: String,
        #[serde(default)]
        source: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
    Screenshot {
        #[serde(default)]
        label: String,
        #[serde(default)]
        play_sound: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
    Url {
        #[serde(default)]
        label: String,
        #[serde(default)]
        url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
    Folder {
        #[serde(default)]
        label: String,
        #[serde(default)]
        page: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
    Back {
        #[serde(default)]
        label: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
    Hotkey {
        #[serde(default)]
        label: String,
        #[serde(default)]
        combo: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
    Media {
        #[serde(default)]
        label: String,
        #[serde(default = "default_media_action")]
        action: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
    Text {
        #[serde(default)]
        label: String,
        #[serde(default)]
        content: String,
        #[serde(default)]
        press_enter: bool,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
    Multi {
        #[serde(default)]
        label: String,
        #[serde(default = "default_multi_delay")]
        delay_ms: u64,
        #[serde(default)]
        steps: Vec<Action>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
}

fn default_media_action() -> String { "play_pause".to_string() }
fn default_multi_delay() -> u64 { 200 }

fn default_volume() -> f32 { 0.8 }
fn default_obs_action() -> String { "start_recording".to_string() }

impl Action {
    pub fn kind(&self) -> &'static str {
        match self {
            Action::Program { .. } => "program",
            Action::Command { .. } => "command",
            Action::Sound { .. } => "sound",
            Action::Obs { .. } => "obs",
            Action::Screenshot { .. } => "screenshot",
            Action::Url { .. } => "url",
            Action::Folder { .. } => "folder",
            Action::Back { .. } => "back",
            Action::Hotkey { .. } => "hotkey",
            Action::Media { .. } => "media",
            Action::Text { .. } => "text",
            Action::Multi { .. } => "multi",
        }
    }

    pub fn label(&self) -> &str {
        match self {
            Action::Program { label, .. }
            | Action::Command { label, .. }
            | Action::Sound { label, .. }
            | Action::Obs { label, .. }
            | Action::Screenshot { label, .. }
            | Action::Url { label, .. }
            | Action::Folder { label, .. }
            | Action::Back { label, .. }
            | Action::Hotkey { label, .. }
            | Action::Media { label, .. }
            | Action::Text { label, .. }
            | Action::Multi { label, .. } => label,
        }
    }

    pub fn set_label(&mut self, value: String) {
        match self {
            Action::Program { label, .. }
            | Action::Command { label, .. }
            | Action::Sound { label, .. }
            | Action::Obs { label, .. }
            | Action::Screenshot { label, .. }
            | Action::Url { label, .. }
            | Action::Folder { label, .. }
            | Action::Back { label, .. }
            | Action::Hotkey { label, .. }
            | Action::Media { label, .. }
            | Action::Text { label, .. }
            | Action::Multi { label, .. } => *label = value,
        }
    }

    pub fn icon_path(&self) -> Option<&str> {
        match self {
            Action::Program { icon, .. }
            | Action::Command { icon, .. }
            | Action::Sound { icon, .. }
            | Action::Obs { icon, .. }
            | Action::Screenshot { icon, .. }
            | Action::Url { icon, .. }
            | Action::Folder { icon, .. }
            | Action::Back { icon, .. }
            | Action::Hotkey { icon, .. }
            | Action::Media { icon, .. }
            | Action::Text { icon, .. }
            | Action::Multi { icon, .. } => icon.as_deref().filter(|s| !s.trim().is_empty()),
        }
    }

    pub fn describe(&self, max_len: usize) -> String {
        let raw = match self {
            Action::Obs { label, action, .. } => {
                if !label.trim().is_empty() {
                    label.clone()
                } else {
                    obs_action_label(action).to_string()
                }
            }
            Action::Program { label, path, .. } => {
                if !label.trim().is_empty() {
                    label.clone()
                } else {
                    Path::new(path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Programa")
                        .to_string()
                }
            }
            Action::Command { label, command, .. } => {
                if !label.trim().is_empty() {
                    label.clone()
                } else if !command.trim().is_empty() {
                    command.clone()
                } else {
                    "Comando".to_string()
                }
            }
            Action::Sound { label, path, .. } => {
                if !label.trim().is_empty() {
                    label.clone()
                } else {
                    Path::new(path)
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or("Sonido")
                        .to_string()
                }
            }
            Action::Screenshot { label, .. } => {
                if !label.trim().is_empty() {
                    label.clone()
                } else {
                    "Captura de pantalla".to_string()
                }
            }
            Action::Url { label, url, .. } => {
                if !label.trim().is_empty() {
                    label.clone()
                } else if !url.trim().is_empty() {
                    url.clone()
                } else {
                    "Abrir URL".to_string()
                }
            }
            Action::Folder { label, page, .. } => {
                if !label.trim().is_empty() {
                    label.clone()
                } else if !page.trim().is_empty() {
                    page.clone()
                } else {
                    "Carpeta".to_string()
                }
            }
            Action::Back { label, .. } => {
                if !label.trim().is_empty() {
                    label.clone()
                } else {
                    "Volver".to_string()
                }
            }
            Action::Hotkey { label, combo, .. } => {
                if !label.trim().is_empty() {
                    label.clone()
                } else if !combo.trim().is_empty() {
                    combo.clone()
                } else {
                    "Atajo".to_string()
                }
            }
            Action::Media { label, action, .. } => {
                if !label.trim().is_empty() {
                    label.clone()
                } else {
                    media_action_label(action).to_string()
                }
            }
            Action::Text { label, content, .. } => {
                if !label.trim().is_empty() {
                    label.clone()
                } else if !content.trim().is_empty() {
                    content.clone()
                } else {
                    "Texto rápido".to_string()
                }
            }
            Action::Multi { label, steps, .. } => {
                if !label.trim().is_empty() {
                    label.clone()
                } else {
                    format!("Macro ({} pasos)", steps.len())
                }
            }
        };
        if raw.chars().count() > max_len {
            let cut: String = raw.chars().take(max_len.saturating_sub(1)).collect();
            format!("{}…", cut.trim_end())
        } else {
            raw
        }
    }

    pub fn default_for_kind(kind: &str) -> Self {
        match kind {
            "program" => Action::Program {
                label: "Programa".to_string(),
                path: String::new(),
                args: String::new(),
                workdir: String::new(),
                icon: None,
            },
            "command" => Action::Command {
                label: "Comando".to_string(),
                command: String::new(),
                workdir: String::new(),
                icon: None,
            },
            "sound" => Action::Sound {
                label: "Sonido".to_string(),
                path: String::new(),
                volume: 0.8,
                icon: None,
            },
            "obs" => Action::Obs {
                label: "Iniciar grabación".to_string(),
                action: "start_recording".to_string(),
                input: String::new(),
                scene: String::new(),
                source: String::new(),
                icon: None,
            },
            "screenshot" => Action::Screenshot {
                label: "Captura de pantalla".to_string(),
                play_sound: false,
                icon: None,
            },
            "url" => Action::Url {
                label: "Abrir URL".to_string(),
                url: "https://".to_string(),
                icon: None,
            },
            "folder" => Action::Folder {
                label: "Carpeta".to_string(),
                page: String::new(),
                icon: None,
            },
            "hotkey" => Action::Hotkey {
                label: "Atajo de teclado".to_string(),
                combo: "Ctrl+Shift+M".to_string(),
                icon: None,
            },
            "media" => Action::Media {
                label: "Reproducir / Pausar".to_string(),
                action: "play_pause".to_string(),
                icon: None,
            },
            "text" => Action::Text {
                label: "Texto rápido".to_string(),
                content: String::new(),
                press_enter: false,
                icon: None,
            },
            "multi" => Action::Multi {
                label: "Multi-Acción".to_string(),
                delay_ms: 200,
                steps: Vec::new(),
                icon: None,
            },
            _ => Action::Back {
                label: "Volver".to_string(),
                icon: None,
            },
        }
    }
}

impl Default for Config {
    fn default() -> Self {
        let mut cfg = Self {
            version: CONFIG_VERSION,
            active_profile: "Principal".to_string(),
            settings: Settings::default(),
            profiles: BTreeMap::new(),
        };
        cfg.profiles = build_default_profiles("Microfono");
        cfg
    }
}

pub fn build_default_profiles(obs_input: &str) -> BTreeMap<String, Profile> {
    let sound_path = paths::default_sounds_dir()
        .join("notificacion.wav")
        .to_string_lossy()
        .to_string();
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".to_string());

    let discord_update = PathBuf::from(&local).join("Discord").join("Update.exe");
    let discord = Action::Program {
        label: "Abrir Discord".to_string(),
        path: if discord_update.exists() {
            discord_update.to_string_lossy().to_string()
        } else {
            "explorer.exe".to_string()
        },
        args: if discord_update.exists() {
            "--processStart Discord.exe".to_string()
        } else {
            r"shell:AppsFolder\com.squirrel.Discord.Discord".to_string()
        },
        workdir: String::new(),
        icon: None,
    };

    let resolve = Action::Program {
        label: "Abrir editor de vídeo".to_string(),
        path: r"C:\Program Files\Blackmagic Design\DaVinci Resolve\Resolve.exe".to_string(),
        args: String::new(),
        workdir: String::new(),
        icon: None,
    };

    let minecraft = Action::Program {
        label: "Abrir Minecraft".to_string(),
        path: PathBuf::from(&windir)
            .join("explorer.exe")
            .to_string_lossy()
            .to_string(),
        args: r"shell:AppsFolder\Microsoft.4297127D64EC6_8wekyb3d8bbwe!Minecraft".to_string(),
        workdir: String::new(),
        icon: None,
    };

    let mut principal = BTreeMap::new();
    principal.insert("F1".into(), Action::Obs { label: "Iniciar grabación".into(), action: "start_recording".into(), input: String::new(), scene: String::new(), source: String::new(), icon: None });
    principal.insert("F2".into(), Action::Obs { label: "Detener grabación".into(), action: "stop_recording".into(), input: String::new(), scene: String::new(), source: String::new(), icon: None });
    principal.insert("F3".into(), Action::Obs { label: "Pausar / reanudar".into(), action: "toggle_pause".into(), input: String::new(), scene: String::new(), source: String::new(), icon: None });
    principal.insert("F4".into(), Action::Obs { label: "Micrófono on/off".into(), action: "toggle_mic".into(), input: obs_input.into(), scene: String::new(), source: String::new(), icon: None });
    principal.insert("F5".into(), Action::Obs { label: "Siguiente escena".into(), action: "next_scene".into(), input: String::new(), scene: String::new(), source: String::new(), icon: None });
    principal.insert("F6".into(), minecraft.clone());
    principal.insert("F7".into(), discord.clone());
    principal.insert("F8".into(), Action::Screenshot { label: "Captura de pantalla".into(), play_sound: false, icon: None });
    principal.insert("F9".into(), Action::Sound { label: "Sonido de notificación".into(), path: sound_path.clone(), volume: 0.8, icon: None });
    principal.insert("F10".into(), resolve.clone());

    let mut streaming = principal.clone();
    streaming.insert("F11".into(), Action::Obs { label: "Stream on/off".into(), action: "toggle_stream".into(), input: String::new(), scene: String::new(), source: String::new(), icon: None });
    streaming.insert("F12".into(), Action::Obs { label: "Guardar repetición".into(), action: "save_replay_buffer".into(), input: String::new(), scene: String::new(), source: String::new(), icon: None });

    let mut edicion = BTreeMap::new();
    edicion.insert("F6".into(), minecraft);
    edicion.insert("F7".into(), discord);
    edicion.insert("F8".into(), Action::Screenshot { label: "Captura de pantalla".into(), play_sound: false, icon: None });
    edicion.insert("F9".into(), Action::Sound { label: "Sonido de notificación".into(), path: sound_path, volume: 0.8, icon: None });
    edicion.insert("F10".into(), resolve);

    let mut map = BTreeMap::new();
    map.insert("Principal".into(), Profile { name: "Principal".into(), bindings: principal, pages: BTreeMap::new() });
    map.insert("Streaming".into(), Profile { name: "Streaming".into(), bindings: streaming, pages: BTreeMap::new() });
    map.insert("Edición".into(), Profile { name: "Edición".into(), bindings: edicion, pages: BTreeMap::new() });
    map
}

impl Config {
    pub fn load_or_default(path: &Path) -> (Self, Option<String>) {
        if path.is_file() {
            match fs::read_to_string(path) {
                Ok(text) => {
                    let clean = text.trim_start_matches('\u{feff}');
                    match serde_json::from_str::<Config>(clean) {
                        Ok(mut cfg) => {
                            cfg.ensure_valid();
                            return (cfg, None);
                        }
                        Err(e) => {
                            let bak = path.with_file_name(format!(
                                "config.corrupt-{}.json",
                                Local::now().format("%Y%m%d-%H%M%S")
                            ));
                            let _ = fs::copy(path, &bak);
                            let mut cfg = Config::default();
                            cfg.ensure_valid();
                            return (
                                cfg,
                                Some(format!("Error leyendo config.json ({e}); se creó respaldo y se usaron predeterminados.")),
                            );
                        }
                    }
                }
                Err(e) => {
                    let mut cfg = Config::default();
                    cfg.ensure_valid();
                    return (cfg, Some(format!("No se pudo leer config.json: {e}")));
                }
            }
        }
        let cfg = Config::default();
        let _ = save_atomic(path, &cfg);
        (cfg, None)
    }

    pub fn ensure_valid(&mut self) {
        if self.profiles.is_empty() {
            self.profiles = build_default_profiles("Microfono");
        }
        if !self.profiles.contains_key(&self.active_profile) {
            if let Some(first) = self.profiles.keys().next().cloned() {
                self.active_profile = first;
            }
        }
    }

    pub fn profile_names(&self) -> Vec<String> {
        self.profiles.keys().cloned().collect()
    }

    pub fn next_profile(&mut self) -> String {
        let names = self.profile_names();
        if names.len() <= 1 {
            return self.active_profile.clone();
        }
        let idx = names
            .iter()
            .position(|n| n == &self.active_profile)
            .unwrap_or(0);
        let next = names[(idx + 1) % names.len()].clone();
        self.active_profile = next.clone();
        next
    }

    pub fn get_binding(&self, profile: &str, page: &str, key: &str) -> Option<&Action> {
        let p = self.profiles.get(profile)?;
        if !page.is_empty() {
            return p.pages.get(page)?.bindings.get(key);
        }
        p.bindings.get(key)
    }

    pub fn set_binding(&mut self, profile: &str, page: &str, key: &str, action: Option<Action>) {
        if let Some(p) = self.profiles.get_mut(profile) {
            let map = if !page.is_empty() {
                match p.pages.get_mut(page) {
                    Some(pg) => &mut pg.bindings,
                    None => return,
                }
            } else {
                &mut p.bindings
            };
            match action {
                Some(a) => {
                    map.insert(key.to_string(), a);
                }
                None => {
                    map.remove(key);
                }
            }
        }
    }
}

pub fn save_atomic(path: &Path, cfg: &Config) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        paths::ensure_dir(parent).map_err(|e| format!("No se pudo crear carpeta config: {e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    let bak = path.with_extension("json.bak");
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Error serializando config: {e}"))?;
    fs::write(&tmp, json.as_bytes())
        .map_err(|e| format!("Error escribiendo config temporal: {e}"))?;
    if path.exists() {
        let _ = fs::copy(path, &bak);
    }
    fs::rename(&tmp, path).map_err(|e| format!("Error reemplazando config.json: {e}"))?;
    Ok(())
}

/// Guardador asíncrono en segundo plano con debounce (350 ms por defecto).
pub struct DebouncedSaver {
    tx: Sender<SaverMsg>,
}

enum SaverMsg {
    Schedule(Config),
    Flush(Config),
    Stop,
}

impl DebouncedSaver {
    pub fn new(path: PathBuf, delay: Duration) -> Self {
        let (tx, rx) = mpsc::channel::<SaverMsg>();
        std::thread::Builder::new()
            .name("config-saver".into())
            .spawn(move || {
                let mut pending: Option<Config> = None;
                let mut deadline: Option<Instant> = None;
                loop {
                    let timeout = deadline
                        .map(|d| d.saturating_duration_since(Instant::now()))
                        .unwrap_or(Duration::from_secs(60));
                    match rx.recv_timeout(timeout) {
                        Ok(SaverMsg::Schedule(cfg)) => {
                            pending = Some(cfg);
                            deadline = Some(Instant::now() + delay);
                        }
                        Ok(SaverMsg::Flush(cfg)) => {
                            let _ = save_atomic(&path, &cfg);
                            pending = None;
                            deadline = None;
                        }
                        Ok(SaverMsg::Stop) => {
                            if let Some(cfg) = pending.take() {
                                let _ = save_atomic(&path, &cfg);
                            }
                            break;
                        }
                        Err(mpsc::RecvTimeoutError::Timeout) => {
                            if let Some(cfg) = pending.take() {
                                let _ = save_atomic(&path, &cfg);
                            }
                            deadline = None;
                        }
                        Err(mpsc::RecvTimeoutError::Disconnected) => {
                            if let Some(cfg) = pending.take() {
                                let _ = save_atomic(&path, &cfg);
                            }
                            break;
                        }
                    }
                }
            })
            .expect("No se pudo iniciar config-saver");
        Self { tx }
    }

    pub fn schedule(&self, cfg: Config) {
        let _ = self.tx.send(SaverMsg::Schedule(cfg));
    }

    pub fn flush(&self, cfg: Config) {
        let _ = self.tx.send(SaverMsg::Flush(cfg));
    }
}

impl Drop for DebouncedSaver {
    fn drop(&mut self) {
        let _ = self.tx.send(SaverMsg::Stop);
    }
}
