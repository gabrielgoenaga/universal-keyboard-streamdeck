use crossbeam_channel::Sender;
use tray_icon::menu::{Menu, MenuEvent, MenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::paths;

#[derive(Debug, Clone, Copy)]
pub enum TrayAction {
    Show,
    NextProfile,
    Quit,
}

pub struct TrayHandle {
    _tray: Option<TrayIcon>,
}

impl TrayHandle {
    pub fn new(tx: Sender<TrayAction>, repaint: Sender<()>) -> Self {
        let menu = Menu::new();
        let show_item = MenuItem::new("Abrir panel", true, None);
        let next_item = MenuItem::new("Siguiente perfil", true, None);
        let quit_item = MenuItem::new("Salir", true, None);
        let show_id = show_item.id().clone();
        let next_id = next_item.id().clone();
        let quit_id = quit_item.id().clone();

        let _ = menu.append(&show_item);
        let _ = menu.append(&next_item);
        let _ = menu.append(&quit_item);

        let icon = load_tray_icon();
        let mut builder = TrayIconBuilder::new()
            .with_menu(Box::new(menu))
            .with_tooltip("Stream Deck Casero (Rust)");
        if let Some(ic) = icon {
            builder = builder.with_icon(ic);
        }
        let tray = builder.build().ok();

        std::thread::Builder::new()
            .name("tray-events".into())
            .spawn(move || {
                let rx = MenuEvent::receiver();
                while let Ok(ev) = rx.recv() {
                    if ev.id == show_id {
                        let _ = tx.send(TrayAction::Show);
                        let _ = repaint.send(());
                    } else if ev.id == next_id {
                        let _ = tx.send(TrayAction::NextProfile);
                        let _ = repaint.send(());
                    } else if ev.id == quit_id {
                        let _ = tx.send(TrayAction::Quit);
                        let _ = repaint.send(());
                        break;
                    }
                }
            })
            .ok();

        Self { _tray: tray }
    }
}

fn load_tray_icon() -> Option<Icon> {
    let p = paths::tray_png_path();
    let img = image::open(p).ok()?.thumbnail(32, 32).to_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).ok()
}
