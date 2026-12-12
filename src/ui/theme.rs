//! Warm granite with mint: the existing Notula identity, set in Segoe UI.

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Visuals,
};
use std::sync::Arc;

pub const RAIL: Color32 = Color32::from_rgb(0x17, 0x16, 0x15);
pub const BG: Color32 = Color32::from_rgb(0x1f, 0x1e, 0x1c);
pub const CARD: Color32 = Color32::from_rgb(0x29, 0x27, 0x25);
pub const RAISED: Color32 = Color32::from_rgb(0x34, 0x31, 0x2e);
pub const HOVER: Color32 = Color32::from_rgb(0x40, 0x3d, 0x39);
pub const LINE: Color32 = Color32::from_rgb(0x41, 0x3e, 0x3a);
pub const TEXT: Color32 = Color32::from_rgb(0xf7, 0xf3, 0xea);
pub const MUTED: Color32 = Color32::from_rgb(0xb3, 0xab, 0x9f);
pub const FAINT: Color32 = Color32::from_rgb(0x7c, 0x76, 0x6d);
pub const MINT: Color32 = Color32::from_rgb(0x97, 0xdd, 0xc4);
pub const MINT_DIM: Color32 = Color32::from_rgb(0x2c, 0x42, 0x39);
pub const SAND: Color32 = Color32::from_rgb(0xeb, 0xb6, 0x7a);
pub const CORAL: Color32 = Color32::from_rgb(0xff, 0x8f, 0x7e);

/// Glyphs from Segoe Fluent Icons / MDL2 Assets.
pub mod icon {
    pub const MIC: &str = "\u{E720}";
    pub const DOC: &str = "\u{E8A5}";
    pub const NOTES: &str = "\u{E70B}";
    pub const HISTORY: &str = "\u{E81C}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const LOCK: &str = "\u{E72E}";
    pub const REFRESH: &str = "\u{E72C}";
    pub const FOLDER: &str = "\u{E8B7}";
    pub const DOWNLOAD: &str = "\u{E896}";
    pub const EDIT: &str = "\u{E70F}";
    pub const CHECK: &str = "\u{E73E}";
    pub const PLAY: &str = "\u{E768}";
    pub const STOP: &str = "\u{E71A}";
    pub const LINK: &str = "\u{E8A7}";
    pub const MINIMIZE: &str = "\u{E921}";
    pub const MAXIMIZE: &str = "\u{E922}";
    pub const RESTORE: &str = "\u{E923}";
    pub const CLOSE: &str = "\u{E8BB}";
    pub const SEARCH: &str = "\u{E721}";
    pub const WARNING: &str = "\u{E7BA}";
}

pub fn font(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn icons(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("icons".into()))
}

/// The one signature: mint is you, sand is the meeting (and imported audio).
pub fn track_color(source: &str) -> Color32 {
    if source == "mic" { MINT } else { SAND }
}

fn load(fonts: &mut FontDefinitions, name: &str, files: &[&str]) -> bool {
    let dir = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    for file in files {
        if let Ok(bytes) = std::fs::read(format!("{dir}\\Fonts\\{file}")) {
            fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
            return true;
        }
    }
    false
}

pub fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let family = |fonts: &mut FontDefinitions, key: FontFamily, name: &str, files: &[&str]| {
        let mut list = fallback.clone();
        if load(fonts, name, files) {
            list.insert(0, name.into());
        }
        fonts.families.insert(key, list);
    };
    family(&mut fonts, FontFamily::Proportional, "ui", &["segoeui.ttf"]);
    family(&mut fonts, FontFamily::Name("bold".into()), "semibold", &["seguisb.ttf", "segoeuib.ttf"]);
    family(&mut fonts, FontFamily::Monospace, "consolas", &["consola.ttf"]);
    family(&mut fonts, FontFamily::Name("icons".into()), "glyphs", &["SegoeIcons.ttf", "segmdl2.ttf"]);
    ctx.set_fonts(fonts);

    let mut v = Visuals::dark();
    v.panel_fill = BG;
    v.window_fill = CARD;
    v.window_stroke = Stroke::new(1.0, LINE);
    v.window_corner_radius = CornerRadius::same(12);
    v.menu_corner_radius = CornerRadius::same(8);
    v.extreme_bg_color = RAIL;
    v.faint_bg_color = CARD;
    v.selection.bg_fill = MINT_DIM;
    v.selection.stroke = Stroke::new(1.0, MINT);
    v.hyperlink_color = MINT;
    let widgets = [
        (&mut v.widgets.noninteractive, BG, LINE),
        (&mut v.widgets.inactive, RAISED, LINE),
        (&mut v.widgets.hovered, HOVER, FAINT),
        (&mut v.widgets.active, HOVER, MINT),
        (&mut v.widgets.open, RAISED, MINT),
    ];
    for (w, fill, stroke) in widgets {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, stroke);
        w.fg_stroke = Stroke::new(1.0, TEXT);
        w.corner_radius = CornerRadius::same(8);
    }
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 8.0);
        s.spacing.button_padding = egui::vec2(12.0, 8.0);
        s.spacing.interact_size.y = 32.0;
        s.spacing.icon_width = 18.0;
        s.text_styles.insert(TextStyle::Body, font(14.0));
        s.text_styles.insert(TextStyle::Button, font(14.0));
        s.text_styles.insert(TextStyle::Small, font(12.0));
        s.text_styles.insert(TextStyle::Heading, bold(20.0));
        s.text_styles.insert(TextStyle::Monospace, mono(12.0));
        s.interaction.selectable_labels = false;
    });
}
