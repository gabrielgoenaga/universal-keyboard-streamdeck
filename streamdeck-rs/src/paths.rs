use std::fs;
use std::path::{Path, PathBuf};

pub const APP_NAME: &str = "StreamDeckCasero";
pub const APP_DISPLAY_NAME: &str = "Stream Deck Casero (Rust)";
pub const APP_VERSION: &str = "2.1.0";

pub fn app_root() -> PathBuf {
    if let Ok(env) = std::env::var("STREAMDECK_HOME") {
        if !env.trim().is_empty() {
            return PathBuf::from(env);
        }
    }
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            // Si corre desde target/release/, subir a streamdeck-rs -> teclado
            let direct_assets = dir.join("assets");
            if direct_assets.is_dir() {
                return dir.to_path_buf();
            }
            if let Some(p1) = dir.parent() {
                if let Some(p2) = p1.parent() {
                    if p2.join("assets").is_dir() {
                        return p2.to_path_buf();
                    }
                    if let Some(p3) = p2.parent() {
                        if p3.join("assets").is_dir() {
                            return p3.to_path_buf();
                        }
                    }
                }
            }
            return dir.to_path_buf();
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn assets_dir() -> PathBuf {
    let root = app_root();
    if root.join("assets").is_dir() {
        return root.join("assets");
    }
    data_dir().join("assets")
}

pub fn icon_png_path() -> PathBuf {
    assets_dir().join("icon.png")
}

pub fn tray_png_path() -> PathBuf {
    let tray = assets_dir().join("tray.png");
    if tray.is_file() {
        tray
    } else {
        icon_png_path()
    }
}

pub fn default_sounds_dir() -> PathBuf {
    assets_dir().join("sounds")
}

pub fn data_dir() -> PathBuf {
    dirs::data_local_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_NAME)
}

pub fn config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(APP_NAME)
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

pub fn logs_dir() -> PathBuf {
    data_dir().join("logs")
}

pub fn log_file_path() -> PathBuf {
    logs_dir().join("app_rs.log")
}

pub fn default_screenshots_dir() -> PathBuf {
    dirs::picture_dir()
        .unwrap_or_else(|| dirs::home_dir().unwrap_or_else(|| PathBuf::from(".")))
        .join("Stream Deck Casero")
        .join("Capturas")
}

pub fn obs_websocket_config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("obs-studio")
        .join("plugin_config")
        .join("obs-websocket")
        .join("config.json")
}

pub fn ensure_dir(path: &Path) -> std::io::Result<()> {
    if !path.exists() {
        fs::create_dir_all(path)?;
    }
    Ok(())
}

/// Expande variables de entorno %VAR% y ~ al estilo Windows.
pub fn expand_path(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(trimmed.len());
    let chars: Vec<char> = trimmed.chars().collect();
    let mut i = 0;
    if chars.first() == Some(&'~') {
        if let Some(home) = dirs::home_dir() {
            out.push_str(&home.to_string_lossy());
            i = 1;
        }
    }
    while i < chars.len() {
        if chars[i] == '%' {
            if let Some(end_rel) = chars[i + 1..].iter().position(|&c| c == '%') {
                let name: String = chars[i + 1..i + 1 + end_rel].iter().collect();
                if let Ok(val) = std::env::var(&name) {
                    out.push_str(&val);
                    i = i + 1 + end_rel + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}
