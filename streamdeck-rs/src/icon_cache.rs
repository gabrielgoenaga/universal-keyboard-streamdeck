use crossbeam_channel::{Receiver, Sender};
use eframe::egui::{self, Color32, ColorImage, TextureHandle, TextureOptions};
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::PathBuf;
use std::thread;

use crate::paths;

const MAX_CACHED_ICONS: usize = 96;

/// Caché LRU acotada en memoria con decodificación asíncrona en hilo worker.
/// Devuelve siempre un placeholder o la textura cacheada sin bloquear el hilo de UI.
pub struct IconCache {
    textures: HashMap<String, TextureHandle>,
    order: VecDeque<String>,
    pending: HashSet<String>,
    job_tx: Sender<String>,
    ready_rx: Receiver<(String, Option<ColorImage>)>,
    placeholder: Option<TextureHandle>,
}

impl IconCache {
    pub fn new(repaint: Sender<()>) -> Self {
        let (job_tx, job_rx) = crossbeam_channel::unbounded::<String>();
        let (ready_tx, ready_rx) = crossbeam_channel::unbounded::<(String, Option<ColorImage>)>();

        thread::Builder::new()
            .name("icon-loader".into())
            .spawn(move || {
                while let Ok(raw_path) = job_rx.recv() {
                    let expanded = paths::expand_path(&raw_path);
                    let img = load_color_image(PathBuf::from(&expanded));
                    let _ = ready_tx.send((raw_path, img));
                    let _ = repaint.send(());
                }
            })
            .expect("No se pudo iniciar hilo icon-loader");

        Self {
            textures: HashMap::new(),
            order: VecDeque::new(),
            pending: HashSet::new(),
            job_tx,
            ready_rx,
            placeholder: None,
        }
    }

    pub fn poll_uploads(&mut self, ctx: &egui::Context) {
        while let Ok((key, maybe_img)) = self.ready_rx.try_recv() {
            self.pending.remove(&key);
            if let Some(img) = maybe_img {
                let tex = ctx.load_texture(format!("icon:{key}"), img, TextureOptions::LINEAR);
                self.insert_lru(key, tex);
            }
        }
    }

    fn insert_lru(&mut self, key: String, tex: TextureHandle) {
        if self.textures.contains_key(&key) {
            self.order.retain(|k| k != &key);
        }
        while self.textures.len() >= MAX_CACHED_ICONS {
            if let Some(oldest) = self.order.pop_front() {
                self.textures.remove(&oldest);
            } else {
                break;
            }
        }
        self.order.push_back(key.clone());
        self.textures.insert(key, tex);
    }

    pub fn get_or_request(&mut self, ctx: &egui::Context, raw_path: &str) -> &TextureHandle {
        if self.textures.contains_key(raw_path) {
            self.order.retain(|k| k != raw_path);
            self.order.push_back(raw_path.to_string());
            return self.textures.get(raw_path).unwrap();
        }
        if !self.pending.contains(raw_path) {
            self.pending.insert(raw_path.to_string());
            let _ = self.job_tx.send(raw_path.to_string());
        }
        if self.placeholder.is_none() {
            let size = [32, 32];
            let pixels = vec![Color32::from_rgb(27, 36, 56); size[0] * size[1]];
            let img = ColorImage { size, pixels };
            self.placeholder = Some(ctx.load_texture("icon:placeholder", img, TextureOptions::NEAREST));
        }
        self.placeholder.as_ref().unwrap()
    }
}

fn load_color_image(path: PathBuf) -> Option<ColorImage> {
    if !path.is_file() {
        return None;
    }
    let dyn_img = image::open(&path).ok()?;
    let thumb = dyn_img.thumbnail(64, 64).to_rgba8();
    let size = [thumb.width() as usize, thumb.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, thumb.as_raw()))
}
