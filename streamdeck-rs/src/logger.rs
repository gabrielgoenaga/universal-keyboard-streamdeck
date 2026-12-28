use chrono::Local;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::sync::Mutex;

use crate::paths;

static LOG_LOCK: Mutex<()> = Mutex::new(());

pub fn init() {
    let _ = paths::ensure_dir(&paths::logs_dir());
    let path = paths::log_file_path();
    // Rotar si supera 2 MB
    if let Ok(meta) = fs::metadata(&path) {
        if meta.len() > 2 * 1024 * 1024 {
            let bak = path.with_file_name("app_rs.log.1");
            let _ = fs::rename(&path, bak);
        }
    }
}

pub fn log(level: &str, module: &str, msg: &str) {
    let line = format!(
        "{} | {:<7} | {} | {}\n",
        Local::now().format("%Y-%m-%d %H:%M:%S"),
        level,
        module,
        msg
    );
    if let Ok(_g) = LOG_LOCK.lock() {
        let path = paths::log_file_path();
        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = f.write_all(line.as_bytes());
        }
    }
    #[cfg(debug_assertions)]
    eprint!("{line}");
}

pub fn info(module: &str, msg: &str) {
    log("INFO", module, msg);
}

pub fn warn(module: &str, msg: &str) {
    log("WARNING", module, msg);
}

pub fn error(module: &str, msg: &str) {
    log("ERROR", module, msg);
}

pub fn tail_lines(max_lines: usize) -> String {
    let path = paths::log_file_path();
    match fs::read_to_string(path) {
        Ok(text) => {
            let lines: Vec<&str> = text.lines().collect();
            let start = lines.len().saturating_sub(max_lines);
            lines[start..].join("\n")
        }
        Err(_) => "Todavía no hay entradas en el registro.".to_string(),
    }
}
