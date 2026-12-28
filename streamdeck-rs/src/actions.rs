use chrono::Local;
use crossbeam_channel::Sender;
use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use crate::config::Action;
use crate::logger;
use crate::obs_service::ObsHandle;
use crate::paths;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

#[derive(Debug, Clone)]
pub struct ActionResult {
    pub key: String,
    pub ok: bool,
    pub message: String,
}

/// Validador de rutas con caché TTL (5 s) para no hacer stat() en cada frame de UI.
pub struct PathValidator {
    cache: HashMap<String, (Instant, bool)>,
    ttl: Duration,
}

impl Default for PathValidator {
    fn default() -> Self {
        Self {
            cache: HashMap::new(),
            ttl: Duration::from_secs(5),
        }
    }
}

impl PathValidator {
    pub fn exists_cached(&mut self, raw: &str) -> bool {
        let expanded = paths::expand_path(raw);
        if expanded.is_empty() {
            return false;
        }
        let now = Instant::now();
        if let Some((t, ok)) = self.cache.get(&expanded) {
            if now.duration_since(*t) < self.ttl {
                return *ok;
            }
        }
        let ok = Path::new(&expanded).exists() || which_in_path(&expanded).is_some();
        if self.cache.len() > 256 {
            self.cache.clear();
        }
        self.cache.insert(expanded, (now, ok));
        ok
    }

    pub fn validate_action(&mut self, action: &Action) -> Option<String> {
        match action {
            Action::Program { path, workdir, .. } => {
                if path.trim().is_empty() {
                    return Some("Falta la ruta del programa.".into());
                }
                if !self.exists_cached(path) {
                    return Some(format!("No se encontró: {path}"));
                }
                if !workdir.trim().is_empty() && !self.exists_cached(workdir) {
                    return Some(format!("Carpeta no existe: {workdir}"));
                }
                None
            }
            Action::Sound { path, .. } => {
                if path.trim().is_empty() {
                    return Some("Falta el archivo de sonido.".into());
                }
                if !self.exists_cached(path) {
                    return Some(format!("Audio no encontrado: {path}"));
                }
                None
            }
            Action::Command { command, workdir, .. } => {
                if command.trim().is_empty() {
                    return Some("El comando está vacío.".into());
                }
                if !workdir.trim().is_empty() && !self.exists_cached(workdir) {
                    return Some(format!("Carpeta no existe: {workdir}"));
                }
                None
            }
            Action::Url { url, .. } => {
                if url.trim().is_empty() {
                    return Some("Falta la URL.".into());
                }
                None
            }
            Action::Folder { page, .. } => {
                if page.trim().is_empty() {
                    return Some("Selecciona una carpeta.".into());
                }
                None
            }
            Action::Hotkey { combo, .. } => {
                if combo.trim().is_empty() {
                    return Some("Indica una combinación (ej. Ctrl+Shift+M).".into());
                }
                None
            }
            Action::Text { content, .. } => {
                if content.is_empty() {
                    return Some("El texto está vacío.".into());
                }
                None
            }
            Action::Multi { steps, .. } => {
                if steps.is_empty() {
                    return Some("Añade al menos un paso a la macro.".into());
                }
                None
            }
            _ => None,
        }
    }
}

fn which_in_path(exe: &str) -> Option<PathBuf> {
    let p = Path::new(exe);
    if p.is_absolute() && p.exists() {
        return Some(p.to_path_buf());
    }
    let path_var = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(exe);
        if cand.is_file() {
            return Some(cand);
        }
        let cand_exe = dir.join(format!("{exe}.exe"));
        if cand_exe.is_file() {
            return Some(cand_exe);
        }
    }
    None
}

/// Motor de ejecución asíncrono (nunca bloquea el hilo de UI).
#[derive(Clone)]
pub struct ActionRunner {
    obs: ObsHandle,
    result_tx: Sender<ActionResult>,
    repaint: Sender<()>,
    audio_lock: Arc<Mutex<()>>,
}

impl ActionRunner {
    pub fn new(obs: ObsHandle, result_tx: Sender<ActionResult>, repaint: Sender<()>) -> Self {
        Self {
            obs,
            result_tx,
            repaint,
            audio_lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn dispatch(&self, key: String, action: Action, screenshots_dir: String, sounds_dir: String) {
        let obs = self.obs.clone();
        let tx = self.result_tx.clone();
        let repaint = self.repaint.clone();
        let audio_lock = Arc::clone(&self.audio_lock);

        thread::Builder::new()
            .name("action-exec".into())
            .spawn(move || {
                let res = execute_action(&key, &action, &obs, &screenshots_dir, &sounds_dir, &audio_lock);
                match &res {
                    Ok(msg) => logger::info("action", &format!("OK [{key}] -> {msg}")),
                    Err(msg) => logger::warn("action", &format!("FAIL [{key}] -> {msg}")),
                }
                let _ = tx.send(ActionResult {
                    key,
                    ok: res.is_ok(),
                    message: res.unwrap_or_else(|e| e),
                });
                let _ = repaint.send(());
            })
            .ok();
    }
}

fn execute_action(
    _key: &str,
    action: &Action,
    obs: &ObsHandle,
    screenshots_dir: &str,
    sounds_dir: &str,
    audio_lock: &Arc<Mutex<()>>,
) -> Result<String, String> {
    match action {
        Action::Program { path, args, workdir, .. } => {
            let expanded = paths::expand_path(path);
            if expanded.is_empty() {
                return Err("Falta indicar el programa.".into());
            }
            let p = Path::new(&expanded);
            let target = if p.exists() {
                expanded.clone()
            } else if let Some(found) = which_in_path(&expanded) {
                found.to_string_lossy().to_string()
            } else {
                return Err(format!("No se encontró el programa: {expanded}"));
            };

            let ext = Path::new(&target)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_lowercase();

            if matches!(ext.as_str(), "lnk" | "url" | "appref-ms") {
                Command::new("cmd")
                    .args(["/C", "start", "", &target])
                    .creation_flags(CREATE_NO_WINDOW)
                    .spawn()
                    .map_err(|e| format!("Error abriendo acceso directo: {e}"))?;
                return Ok(format!("Abriendo «{}».", Path::new(&target).file_stem().and_then(|s| s.to_str()).unwrap_or(&target)));
            }

            let mut cmd = if matches!(ext.as_str(), "bat" | "cmd") {
                let mut c = Command::new("cmd");
                let full = if args.trim().is_empty() {
                    format!("\"{target}\"")
                } else {
                    format!("\"{target}\" {}", args.trim())
                };
                c.args(["/C", &full]).creation_flags(CREATE_NO_WINDOW);
                c
            } else {
                let mut c = Command::new(&target);
                if !args.trim().is_empty() {
                    // Respetar argumentos simples (incluyendo shell:AppsFolder\...)
                    for part in split_args(args) {
                        c.arg(part);
                    }
                }
                c.creation_flags(CREATE_NEW_PROCESS_GROUP);
                c
            };

            let wd = paths::expand_path(workdir);
            if !wd.is_empty() && Path::new(&wd).is_dir() {
                cmd.current_dir(wd);
            }
            cmd.spawn().map_err(|e| format!("Error iniciando «{target}»: {e}"))?;
            Ok(format!(
                "Abriendo «{}».",
                Path::new(&target).file_name().and_then(|s| s.to_str()).unwrap_or(&target)
            ))
        }
        Action::Command { command, workdir, .. } => {
            if command.trim().is_empty() {
                return Err("El comando está vacío.".into());
            }
            let mut cmd = Command::new("cmd");
            cmd.args(["/C", command.trim()])
                .creation_flags(CREATE_NO_WINDOW);
            let wd = paths::expand_path(workdir);
            if !wd.is_empty() {
                if !Path::new(&wd).is_dir() {
                    return Err(format!("La carpeta de trabajo no existe: {wd}"));
                }
                cmd.current_dir(wd);
            }
            cmd.spawn().map_err(|e| format!("Error ejecutando comando: {e}"))?;
            Ok(format!("Comando ejecutado: {}", command.trim()))
        }
        Action::Url { url, .. } => {
            let mut u = url.trim().to_string();
            if u.is_empty() {
                return Err("Falta la URL.".into());
            }
            if !u.starts_with("http://") && !u.starts_with("https://") {
                u = format!("https://{u}");
            }
            Command::new("cmd")
                .args(["/C", "start", "", &u])
                .creation_flags(CREATE_NO_WINDOW)
                .spawn()
                .map_err(|e| format!("Error abriendo URL: {e}"))?;
            Ok(format!("URL abierta: {u}"))
        }
        Action::Sound { path, volume, .. } => play_sound_file(path, *volume, audio_lock),
        Action::Screenshot { play_sound, .. } => {
            let folder_str = paths::expand_path(screenshots_dir);
            if folder_str.is_empty() {
                return Err("No hay carpeta de capturas configurada.".into());
            }
            let folder = PathBuf::from(&folder_str);
            paths::ensure_dir(&folder).map_err(|e| format!("No se pudo crear carpeta: {e}"))?;
            let fname = format!("Captura_{}.png", Local::now().format("%Y-%m-%d_%H-%M-%S_%3f"));
            let target = folder.join(&fname);
            capture_all_screens_png(&target)?;
            if *play_sound {
                let shutter = PathBuf::from(paths::expand_path(sounds_dir)).join("camara.wav");
                if shutter.is_file() {
                    let _ = play_sound_file(&shutter.to_string_lossy(), 0.7, audio_lock);
                }
            }
            Ok(format!("Captura guardada: {fname}"))
        }
        Action::Obs { action, input, scene, source, .. } => {
            obs.execute_sync(action.clone(), input.clone(), scene.clone(), source.clone())
        }
        Action::Hotkey { combo, .. } => send_hotkey_combo(combo),
        Action::Media { action, .. } => send_media_key(action),
        Action::Text { content, press_enter, .. } => send_unicode_text(content, *press_enter),
        Action::Multi { delay_ms, steps, .. } => {
            if steps.is_empty() {
                return Err("La multi-acción no tiene pasos.".into());
            }
            let delay = Duration::from_millis((*delay_ms).min(10_000));
            let mut ok_count = 0usize;
            for (i, step) in steps.iter().enumerate() {
                if matches!(step, Action::Multi { .. }) {
                    continue; // Evitar recursión infinita
                }
                match execute_action(_key, step, obs, screenshots_dir, sounds_dir, audio_lock) {
                    Ok(_) => ok_count += 1,
                    Err(e) => return Err(format!("Paso {} falló: {e}", i + 1)),
                }
                if i + 1 < steps.len() && !delay.is_zero() {
                    thread::sleep(delay);
                }
            }
            Ok(format!("Multi-acción ejecutada ({ok_count}/{} pasos).", steps.len()))
        }
        Action::Folder { page, .. } => Ok(format!("Carpeta: {page}")),
        Action::Back { .. } => Ok("Volver a Inicio".into()),
    }
}

fn split_args(args: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut curr = String::new();
    let mut in_quotes = false;
    for ch in args.chars() {
        match ch {
            '"' => in_quotes = !in_quotes,
            ' ' | '\t' if !in_quotes => {
                if !curr.is_empty() {
                    out.push(std::mem::take(&mut curr));
                }
            }
            _ => curr.push(ch),
        }
    }
    if !curr.is_empty() {
        out.push(curr);
    }
    out
}

fn play_sound_file(raw_path: &str, volume: f32, audio_lock: &Arc<Mutex<()>>) -> Result<String, String> {
    let expanded = paths::expand_path(raw_path);
    let p = Path::new(&expanded);
    if !p.is_file() {
        return Err(format!("No se encontró el archivo de sonido: {expanded}"));
    }
    let _g = audio_lock.lock().map_err(|_| "Audio ocupado")?;
    let (_stream, handle) =
        rodio::OutputStream::try_default().map_err(|e| format!("Sin salida de audio: {e}"))?;
    let sink = rodio::Sink::try_new(&handle).map_err(|e| format!("Error creando sink: {e}"))?;
    let file = File::open(p).map_err(|e| format!("Error abriendo audio: {e}"))?;
    let source = rodio::Decoder::new(BufReader::new(file))
        .map_err(|e| format!("Formato de audio no soportado: {e}"))?;
    sink.set_volume(volume.clamp(0.0, 1.0));
    sink.append(source);
    let name = p.file_name().and_then(|s| s.to_str()).unwrap_or("audio");
    sink.sleep_until_end();
    Ok(format!("Reproducido «{name}»."))
}

/// Captura de todos los monitores usando Win32 GDI BitBlt (cero dependencias pesadas).
fn capture_all_screens_png(out_path: &Path) -> Result<(), String> {
    use windows_sys::Win32::Graphics::Gdi::{
        BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC,
        GetDIBits, ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
        SRCCOPY,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };

    unsafe {
        let x = GetSystemMetrics(SM_XVIRTUALSCREEN);
        let y = GetSystemMetrics(SM_YVIRTUALSCREEN);
        let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
        let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
        if w <= 0 || h <= 0 {
            return Err("Resolución de pantalla inválida.".into());
        }

        let hdc_screen = GetDC(std::ptr::null_mut());
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let hbm = CreateCompatibleBitmap(hdc_screen, w, h);
        let old = SelectObject(hdc_mem, hbm);

        let ok = BitBlt(hdc_mem, 0, 0, w, h, hdc_screen, x, y, SRCCOPY);
        if ok == 0 {
            SelectObject(hdc_mem, old);
            DeleteObject(hbm);
            DeleteDC(hdc_mem);
            ReleaseDC(std::ptr::null_mut(), hdc_screen);
            return Err("BitBlt falló al capturar pantalla.".into());
        }

        let mut bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                biSizeImage: 0,
                biXPelsPerMeter: 0,
                biYPelsPerMeter: 0,
                biClrUsed: 0,
                biClrImportant: 0,
            },
            bmiColors: [std::mem::zeroed()],
        };

        let mut buf = vec![0u8; (w * h * 4) as usize];
        GetDIBits(
            hdc_mem,
            hbm,
            0,
            h as u32,
            buf.as_mut_ptr() as *mut _,
            &mut bmi,
            DIB_RGB_COLORS,
        );

        SelectObject(hdc_mem, old);
        DeleteObject(hbm);
        DeleteDC(hdc_mem);
        ReleaseDC(std::ptr::null_mut(), hdc_screen);

        // Convertir BGRA -> RGBA
        for px in buf.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }

        image::save_buffer(out_path, &buf, w as u32, h as u32, image::ColorType::Rgba8)
            .map_err(|e| format!("Error guardando PNG: {e}"))?;
        Ok(())
    }
}

/// Parsea una combinación tipo "Ctrl+Shift+M" o "Win+S" y la envía vía Win32 SendInput.
fn send_hotkey_combo(combo: &str) -> Result<String, String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    };

    let mut vks: Vec<u16> = Vec::new();
    for raw in combo.split('+') {
        let token = raw.trim().to_lowercase();
        if token.is_empty() {
            continue;
        }
        let vk = name_to_vk(&token)
            .ok_or_else(|| format!("Tecla no reconocida en atajo: «{}»", raw.trim()))?;
        vks.push(vk);
    }
    if vks.is_empty() {
        return Err("La combinación de teclas está vacía.".into());
    }

    let mut inputs: Vec<INPUT> = Vec::with_capacity(vks.len() * 2);
    for &vk in &vks {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: 0,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    for &vk in vks.iter().rev() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }

    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
    Ok(format!("Atajo enviado: {combo}"))
}

fn send_media_key(action: &str) -> Result<String, String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        VK_MEDIA_NEXT_TRACK, VK_MEDIA_PLAY_PAUSE, VK_MEDIA_PREV_TRACK, VK_MEDIA_STOP,
        VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
    };

    let (vk, label) = match action {
        "play_pause" => (VK_MEDIA_PLAY_PAUSE, "Play/Pausa"),
        "next" => (VK_MEDIA_NEXT_TRACK, "Siguiente pista"),
        "prev" => (VK_MEDIA_PREV_TRACK, "Pista anterior"),
        "stop" => (VK_MEDIA_STOP, "Detener"),
        "vol_up" => (VK_VOLUME_UP, "Subir volumen"),
        "vol_down" => (VK_VOLUME_DOWN, "Bajar volumen"),
        "mute" => (VK_VOLUME_MUTE, "Silenciar sistema"),
        other => return Err(format!("Acción multimedia desconocida: {other}")),
    };

    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: 0,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        },
    ];
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
    Ok(format!("Multimedia: {label}"))
}

fn send_unicode_text(content: &str, press_enter: bool) -> Result<String, String> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
        KEYEVENTF_UNICODE, VK_RETURN,
    };

    if content.is_empty() {
        return Err("El texto está vacío.".into());
    }
    let mut inputs: Vec<INPUT> = Vec::with_capacity(content.len() * 2 + 2);
    for unit in content.encode_utf16() {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: 0,
                    wScan: unit,
                    dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    if press_enter {
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_RETURN,
                    wScan: 0,
                    dwFlags: 0,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
        inputs.push(INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VK_RETURN,
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        });
    }
    unsafe {
        SendInput(
            inputs.len() as u32,
            inputs.as_ptr(),
            std::mem::size_of::<INPUT>() as i32,
        );
    }
    Ok(format!("Texto escrito ({} caracteres).", content.chars().count()))
}

fn name_to_vk(token: &str) -> Option<u16> {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    let vk = match token {
        "ctrl" | "control" => VK_CONTROL,
        "alt" => VK_MENU,
        "shift" | "mayus" => VK_SHIFT,
        "win" | "super" | "meta" => VK_LWIN,
        "enter" | "return" => VK_RETURN,
        "esc" | "escape" => VK_ESCAPE,
        "tab" => VK_TAB,
        "space" | "espacio" => VK_SPACE,
        "backspace" | "retroceso" => VK_BACK,
        "del" | "delete" | "supr" => VK_DELETE,
        "ins" | "insert" => VK_INSERT,
        "home" | "inicio" => VK_HOME,
        "end" | "fin" => VK_END,
        "pgup" | "pageup" => VK_PRIOR,
        "pgdn" | "pagedown" => VK_NEXT,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "f1" => VK_F1,
        "f2" => VK_F2,
        "f3" => VK_F3,
        "f4" => VK_F4,
        "f5" => VK_F5,
        "f6" => VK_F6,
        "f7" => VK_F7,
        "f8" => VK_F8,
        "f9" => VK_F9,
        "f10" => VK_F10,
        "f11" => VK_F11,
        "f12" => VK_F12,
        s if s.len() == 1 => {
            let b = s.as_bytes()[0].to_ascii_uppercase();
            if b.is_ascii_alphanumeric() {
                b as u16
            } else {
                return None;
            }
        }
        _ => return None,
    };
    Some(vk)
}
