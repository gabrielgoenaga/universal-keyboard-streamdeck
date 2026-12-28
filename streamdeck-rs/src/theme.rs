use eframe::egui::{self, Color32, CornerRadius, Stroke, Visuals};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    Dark,
    FrutigerAero,
    Cyberpunk,
    Nord,
    Light,
}

impl ThemeKind {
    pub const ALL: &'static [(ThemeKind, &'static str, &'static str)] = &[
        (ThemeKind::Dark, "dark", "Oscuro (Midnight)"),
        (ThemeKind::FrutigerAero, "frutiger_aero", "Frutiger Aero (2007)"),
        (ThemeKind::Cyberpunk, "cyberpunk", "Cyberpunk Neon"),
        (ThemeKind::Nord, "nord", "Nord Frost"),
        (ThemeKind::Light, "light", "Claro (Minimal)"),
    ];

    pub fn from_id(id: &str) -> Self {
        match id {
            "frutiger_aero" => ThemeKind::FrutigerAero,
            "cyberpunk" => ThemeKind::Cyberpunk,
            "nord" => ThemeKind::Nord,
            "light" => ThemeKind::Light,
            _ => ThemeKind::Dark,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            ThemeKind::Dark => "dark",
            ThemeKind::FrutigerAero => "frutiger_aero",
            ThemeKind::Cyberpunk => "cyberpunk",
            ThemeKind::Nord => "nord",
            ThemeKind::Light => "light",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ThemeKind::Dark => "Oscuro (Midnight)",
            ThemeKind::FrutigerAero => "Frutiger Aero (2007)",
            ThemeKind::Cyberpunk => "Cyberpunk Neon",
            ThemeKind::Nord => "Nord Frost",
            ThemeKind::Light => "Claro (Minimal)",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Palette {
    pub kind: ThemeKind,
    pub is_light: bool,
    pub glossy: bool,
    pub bg: Color32,
    pub bg_bottom: Color32,
    pub sidebar: Color32,
    pub card: Color32,
    pub card_hover: Color32,
    pub card_selected: Color32,
    pub editor: Color32,
    pub input: Color32,
    pub border: Color32,
    pub border_soft: Color32,
    pub text: Color32,
    pub text_soft: Color32,
    pub muted: Color32,
    pub muted_dark: Color32,
    pub accent: Color32,
    pub accent_soft: Color32,
    pub cyan: Color32,
    pub green: Color32,
    pub green_soft: Color32,
    pub red: Color32,
    pub red_soft: Color32,
    pub amber: Color32,
    pub amber_soft: Color32,
}

pub fn palette(kind: ThemeKind) -> Palette {
    match kind {
        ThemeKind::Dark => Palette {
            kind,
            is_light: false,
            glossy: false,
            bg: Color32::from_rgb(0x0B, 0x10, 0x20),
            bg_bottom: Color32::from_rgb(0x0B, 0x10, 0x20),
            sidebar: Color32::from_rgb(0x0D, 0x15, 0x28),
            card: Color32::from_rgb(0x14, 0x1D, 0x33),
            card_hover: Color32::from_rgb(0x1B, 0x28, 0x44),
            card_selected: Color32::from_rgb(0x1D, 0x2A, 0x4D),
            editor: Color32::from_rgb(0x0F, 0x18, 0x2C),
            input: Color32::from_rgb(0x16, 0x21, 0x3A),
            border: Color32::from_rgb(0x24, 0x33, 0x54),
            border_soft: Color32::from_rgb(0x1B, 0x29, 0x44),
            text: Color32::from_rgb(0xE8, 0xED, 0xF7),
            text_soft: Color32::from_rgb(0xC7, 0xD2, 0xE5),
            muted: Color32::from_rgb(0x8F, 0xA0, 0xBA),
            muted_dark: Color32::from_rgb(0x64, 0x74, 0x8B),
            accent: Color32::from_rgb(0x7C, 0x5C, 0xFF),
            accent_soft: Color32::from_rgb(0x2A, 0x23, 0x50),
            cyan: Color32::from_rgb(0x22, 0xD3, 0xEE),
            green: Color32::from_rgb(0x22, 0xC5, 0x5E),
            green_soft: Color32::from_rgb(0x12, 0x35, 0x24),
            red: Color32::from_rgb(0xF4, 0x3F, 0x5E),
            red_soft: Color32::from_rgb(0x3A, 0x15, 0x24),
            amber: Color32::from_rgb(0xF5, 0x9E, 0x0B),
            amber_soft: Color32::from_rgb(0x3A, 0x2A, 0x10),
        },
        ThemeKind::FrutigerAero => Palette {
            kind,
            is_light: true,
            glossy: true,
            bg: Color32::from_rgb(0xA6, 0xDF, 0xF8),
            bg_bottom: Color32::from_rgb(0xE7, 0xFA, 0xFF),
            sidebar: Color32::from_rgb(0xD8, 0xF2, 0xFC),
            card: Color32::from_rgba_unmultiplied(0xF5, 0xFC, 0xFF, 0xE8),
            card_hover: Color32::from_rgba_unmultiplied(0xFF, 0xFF, 0xFF, 0xFA),
            card_selected: Color32::from_rgb(0xD3, 0xF2, 0xFF),
            editor: Color32::from_rgb(0xE3, 0xF6, 0xFD),
            input: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            border: Color32::from_rgb(0x5B, 0xB9, 0xE5),
            border_soft: Color32::from_rgb(0x88, 0xCE, 0xED),
            text: Color32::from_rgb(0x0A, 0x2A, 0x43),
            text_soft: Color32::from_rgb(0x1A, 0x44, 0x62),
            muted: Color32::from_rgb(0x3E, 0x6C, 0x8A),
            muted_dark: Color32::from_rgb(0x59, 0x83, 0x9E),
            accent: Color32::from_rgb(0x00, 0x9A, 0xE0),
            accent_soft: Color32::from_rgb(0xC5, 0xEC, 0xFD),
            cyan: Color32::from_rgb(0x00, 0x96, 0xC7),
            green: Color32::from_rgb(0x1D, 0xB9, 0x54),
            green_soft: Color32::from_rgb(0xD7, 0xF7, 0xE2),
            red: Color32::from_rgb(0xE0, 0x3A, 0x54),
            red_soft: Color32::from_rgb(0xFC, 0xE0, 0xE5),
            amber: Color32::from_rgb(0xD9, 0x77, 0x06),
            amber_soft: Color32::from_rgb(0xFE, 0xF0, 0xD2),
        },
        ThemeKind::Cyberpunk => Palette {
            kind,
            is_light: false,
            glossy: false,
            bg: Color32::from_rgb(0x0A, 0x06, 0x14),
            bg_bottom: Color32::from_rgb(0x15, 0x08, 0x24),
            sidebar: Color32::from_rgb(0x0E, 0x08, 0x1B),
            card: Color32::from_rgb(0x17, 0x0E, 0x2A),
            card_hover: Color32::from_rgb(0x24, 0x13, 0x3E),
            card_selected: Color32::from_rgb(0x2D, 0x14, 0x46),
            editor: Color32::from_rgb(0x10, 0x09, 0x1E),
            input: Color32::from_rgb(0x1B, 0x11, 0x30),
            border: Color32::from_rgb(0x4B, 0x1E, 0x6A),
            border_soft: Color32::from_rgb(0x31, 0x16, 0x49),
            text: Color32::from_rgb(0xF8, 0xEC, 0xFF),
            text_soft: Color32::from_rgb(0xE0, 0xC8, 0xF5),
            muted: Color32::from_rgb(0xA4, 0x82, 0xC4),
            muted_dark: Color32::from_rgb(0x76, 0x56, 0x94),
            accent: Color32::from_rgb(0xFF, 0x2A, 0x85),
            accent_soft: Color32::from_rgb(0x3F, 0x11, 0x31),
            cyan: Color32::from_rgb(0x00, 0xF0, 0xFF),
            green: Color32::from_rgb(0x2A, 0xF5, 0x98),
            green_soft: Color32::from_rgb(0x0D, 0x33, 0x28),
            red: Color32::from_rgb(0xFF, 0x3B, 0x6B),
            red_soft: Color32::from_rgb(0x42, 0x10, 0x22),
            amber: Color32::from_rgb(0xFF, 0xC3, 0x00),
            amber_soft: Color32::from_rgb(0x3B, 0x2D, 0x08),
        },
        ThemeKind::Nord => Palette {
            kind,
            is_light: false,
            glossy: false,
            bg: Color32::from_rgb(0x2E, 0x34, 0x40),
            bg_bottom: Color32::from_rgb(0x2E, 0x34, 0x40),
            sidebar: Color32::from_rgb(0x27, 0x2C, 0x36),
            card: Color32::from_rgb(0x3B, 0x42, 0x52),
            card_hover: Color32::from_rgb(0x43, 0x4C, 0x5E),
            card_selected: Color32::from_rgb(0x4C, 0x56, 0x6A),
            editor: Color32::from_rgb(0x32, 0x38, 0x46),
            input: Color32::from_rgb(0x43, 0x4C, 0x5E),
            border: Color32::from_rgb(0x52, 0x5D, 0x73),
            border_soft: Color32::from_rgb(0x45, 0x4F, 0x63),
            text: Color32::from_rgb(0xEC, 0xEF, 0xF4),
            text_soft: Color32::from_rgb(0xD8, 0xDE, 0xE9),
            muted: Color32::from_rgb(0xA5, 0xB0, 0xC4),
            muted_dark: Color32::from_rgb(0x7B, 0x87, 0x9C),
            accent: Color32::from_rgb(0x88, 0xC0, 0xD0),
            accent_soft: Color32::from_rgb(0x39, 0x4E, 0x5E),
            cyan: Color32::from_rgb(0x8F, 0xBC, 0xBB),
            green: Color32::from_rgb(0xA3, 0xBE, 0x8C),
            green_soft: Color32::from_rgb(0x36, 0x43, 0x35),
            red: Color32::from_rgb(0xBF, 0x61, 0x6A),
            red_soft: Color32::from_rgb(0x46, 0x2F, 0x34),
            amber: Color32::from_rgb(0xEB, 0xCB, 0x8B),
            amber_soft: Color32::from_rgb(0x47, 0x40, 0x31),
        },
        ThemeKind::Light => Palette {
            kind,
            is_light: true,
            glossy: false,
            bg: Color32::from_rgb(0xF1, 0xF5, 0xF9),
            bg_bottom: Color32::from_rgb(0xF1, 0xF5, 0xF9),
            sidebar: Color32::from_rgb(0xE8, 0xEE, 0xF5),
            card: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            card_hover: Color32::from_rgb(0xF8, 0xFA, 0xFC),
            card_selected: Color32::from_rgb(0xE0, 0xE7, 0xFF),
            editor: Color32::from_rgb(0xF8, 0xFA, 0xFC),
            input: Color32::from_rgb(0xFF, 0xFF, 0xFF),
            border: Color32::from_rgb(0xCB, 0xD5, 0xE1),
            border_soft: Color32::from_rgb(0xE2, 0xE8, 0xF0),
            text: Color32::from_rgb(0x0F, 0x17, 0x2A),
            text_soft: Color32::from_rgb(0x33, 0x41, 0x55),
            muted: Color32::from_rgb(0x64, 0x74, 0x8B),
            muted_dark: Color32::from_rgb(0x94, 0xA3, 0xB8),
            accent: Color32::from_rgb(0x4F, 0x46, 0xE5),
            accent_soft: Color32::from_rgb(0xE0, 0xE7, 0xFF),
            cyan: Color32::from_rgb(0x08, 0x91, 0xB2),
            green: Color32::from_rgb(0x16, 0xA3, 0x4A),
            green_soft: Color32::from_rgb(0xDC, 0xFC, 0xE7),
            red: Color32::from_rgb(0xE1, 0x1D, 0x48),
            red_soft: Color32::from_rgb(0xFF, 0xE4, 0xE6),
            amber: Color32::from_rgb(0xD9, 0x77, 0x06),
            amber_soft: Color32::from_rgb(0xFE, 0xF3, 0xC7),
        },
    }
}

pub fn type_color(kind: &str) -> Color32 {
    match kind {
        "program" => Color32::from_rgb(0x02, 0x84, 0xC7),
        "command" => Color32::from_rgb(0xD9, 0x77, 0x06),
        "sound" => Color32::from_rgb(0x7C, 0x3A, 0xED),
        "obs" => Color32::from_rgb(0xE1, 0x1D, 0x48),
        "screenshot" => Color32::from_rgb(0x16, 0xA3, 0x4A),
        "url" => Color32::from_rgb(0x08, 0x91, 0xB2),
        "folder" => Color32::from_rgb(0xDB, 0x27, 0x77),
        "hotkey" => Color32::from_rgb(0x05, 0x96, 0x69),
        "media" => Color32::from_rgb(0xE1, 0x1D, 0x48),
        "text" => Color32::from_rgb(0x25, 0x63, 0xEB),
        "multi" => Color32::from_rgb(0x93, 0x33, 0xEA),
        "back" => Color32::from_rgb(0x64, 0x74, 0x8B),
        _ => Color32::from_rgb(0x64, 0x74, 0x8B),
    }
}

pub fn type_bg(kind: &str, is_light: bool) -> Color32 {
    if is_light {
        match kind {
            "program" => Color32::from_rgb(0xD6, 0xEE, 0xFA),
            "command" => Color32::from_rgb(0xFE, 0xEF, 0xD3),
            "sound" => Color32::from_rgb(0xED, 0xE5, 0xFC),
            "obs" => Color32::from_rgb(0xFC, 0xDE, 0xE5),
            "screenshot" => Color32::from_rgb(0xD8, 0xF7, 0xE2),
            "url" => Color32::from_rgb(0xD2, 0xF2, 0xF8),
            "folder" => Color32::from_rgb(0xFC, 0xE0, 0xEE),
            "hotkey" => Color32::from_rgb(0xD1, 0xFA, 0xE5),
            "media" => Color32::from_rgb(0xFC, 0xE0, 0xE7),
            "text" => Color32::from_rgb(0xDB, 0xEA, 0xFE),
            "multi" => Color32::from_rgb(0xF3, 0xE8, 0xFF),
            _ => Color32::from_rgb(0xE2, 0xE8, 0xF0),
        }
    } else {
        match kind {
            "program" => Color32::from_rgb(0x12, 0x30, 0x4A),
            "command" => Color32::from_rgb(0x3A, 0x2A, 0x10),
            "sound" => Color32::from_rgb(0x2A, 0x23, 0x50),
            "obs" => Color32::from_rgb(0x3A, 0x15, 0x24),
            "screenshot" => Color32::from_rgb(0x12, 0x35, 0x24),
            "url" => Color32::from_rgb(0x0E, 0x33, 0x40),
            "folder" => Color32::from_rgb(0x3B, 0x18, 0x30),
            "hotkey" => Color32::from_rgb(0x0F, 0x35, 0x2A),
            "media" => Color32::from_rgb(0x3E, 0x16, 0x22),
            "text" => Color32::from_rgb(0x13, 0x2A, 0x4D),
            "multi" => Color32::from_rgb(0x2F, 0x1D, 0x4A),
            "back" => Color32::from_rgb(0x1E, 0x29, 0x3B),
            _ => Color32::from_rgb(0x1B, 0x24, 0x38),
        }
    }
}

pub fn type_glyph(kind: &str) -> &'static str {
    match kind {
        "program" => "APP",
        "command" => "CMD",
        "sound" => "SFX",
        "obs" => "OBS",
        "screenshot" => "CAP",
        "url" => "URL",
        "folder" => "DIR",
        "hotkey" => "KEY",
        "media" => "MED",
        "text" => "TXT",
        "multi" => "MAC",
        "back" => "<-",
        _ => "--",
    }
}

pub fn apply_theme(ctx: &egui::Context, p: Palette) {
    let mut visuals = if p.is_light { Visuals::light() } else { Visuals::dark() };
    visuals.window_fill = p.bg;
    visuals.panel_fill = p.bg;
    visuals.extreme_bg_color = p.input;
    visuals.faint_bg_color = p.card;
    visuals.override_text_color = Some(p.text);
    visuals.selection.bg_fill = p.accent_soft;
    visuals.selection.stroke = Stroke::new(1.0_f32, p.accent);

    visuals.widgets.noninteractive.bg_fill = p.card;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, p.text_soft);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, p.border_soft);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(8);

    visuals.widgets.inactive.bg_fill = p.input;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, p.border);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(8);

    visuals.widgets.hovered.bg_fill = p.card_hover;
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, p.text);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(8);

    visuals.widgets.active.bg_fill = p.accent;
    visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, p.accent);
    visuals.widgets.active.corner_radius = CornerRadius::same(8);

    ctx.set_visuals(visuals);
}
