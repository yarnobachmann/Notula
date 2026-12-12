use super::theme::{self, *};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Frame, Margin, Rect, Response, Sense, Stroke,
    StrokeKind, Ui,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Danger,
    Secondary,
    Ghost,
}

/// A button with an optional leading glyph. `width` of 0 sizes to the content.
pub fn button(ui: &mut Ui, glyph: &str, text: &str, kind: Kind, enabled: bool, width: f32) -> Response {
    let height = 36.0;
    let label = ui.painter().layout_no_wrap(text.to_string(), bold(14.0), TEXT);
    let icon_w = if glyph.is_empty() { 0.0 } else if text.is_empty() { 16.0 } else { 26.0 };
    let pad = if text.is_empty() { 11.0 } else { 18.0 };
    let width = if width > 0.0 { width } else { label.size().x + icon_w + pad * 2.0 };
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    let hover = ui.ctx().animate_bool_with_time(response.id, enabled && response.hovered(), 0.12);
    let (fill, ink, border) = match kind {
        _ if !enabled => (CARD, FAINT, LINE),
        Kind::Primary => (MINT.lerp_to_gamma(Color32::WHITE, hover * 0.25), RAIL, Color32::TRANSPARENT),
        Kind::Danger => (CORAL.lerp_to_gamma(Color32::WHITE, hover * 0.25), RAIL, Color32::TRANSPARENT),
        Kind::Secondary => (RAISED.lerp_to_gamma(HOVER, hover), TEXT, LINE),
        Kind::Ghost => (Color32::TRANSPARENT.lerp_to_gamma(RAISED, hover), TEXT, Color32::TRANSPARENT),
    };
    let radius = CornerRadius::same(8);
    ui.painter().rect(rect, radius, fill, Stroke::new(1.0, border), StrokeKind::Inside);
    if response.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), radius, Stroke::new(1.5, MINT), StrokeKind::Outside);
    }
    let content = label.size().x + icon_w;
    let mut x = rect.center().x - if text.is_empty() { 8.0 } else { content / 2.0 };
    if !glyph.is_empty() {
        ui.painter().text(pos2(x + 8.0, rect.center().y), Align2::CENTER_CENTER, glyph, icons(15.0), ink);
        x += icon_w;
    }
    if !text.is_empty() {
        let galley = ui.painter().layout_no_wrap(text.to_string(), bold(14.0), ink);
        ui.painter().galley(pos2(x, rect.center().y - galley.size().y / 2.0), galley, ink);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, if text.is_empty() { glyph } else { text }));
    if enabled { response.on_hover_cursor(CursorIcon::PointingHand) } else { response }
}

pub fn icon_button(ui: &mut Ui, glyph: &str, tip: &str, enabled: bool) -> Response {
    button(ui, glyph, "", Kind::Ghost, enabled, 36.0).on_hover_text(tip)
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0, TEXT.gamma_multiply(0.08)))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(20))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

pub fn heading(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(bold(16.0)).color(TEXT));
}

/// A group on the page itself: a heading over a hairline, no box.
pub fn section(ui: &mut Ui, title: &str) {
    ui.add_space(16.0);
    heading(ui, title);
    ui.separator();
}

pub fn caption(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).font(bold(12.5)).color(MUTED));
}

pub fn muted(ui: &mut Ui, text: &str) {
    ui.label(egui::RichText::new(text).color(MUTED));
}

pub fn toggle(ui: &mut Ui, on: &mut bool, text: &str, enabled: bool) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), font(14.0), if enabled { TEXT } else { FAINT });
    let size = vec2(48.0 + galley.size().x, 26.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, mut response) = ui.allocate_exact_size(size, sense);
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time(response.id, *on && enabled, 0.15);
    let track = Rect::from_min_size(pos2(rect.left(), rect.center().y - 10.0), vec2(36.0, 20.0));
    ui.painter().rect_filled(track, CornerRadius::same(10), HOVER.lerp_to_gamma(MINT, t));
    let knob = pos2(track.left() + 10.0 + 16.0 * t, track.center().y);
    ui.painter().circle_filled(knob, 7.0, TEXT.lerp_to_gamma(RAIL, t));
    ui.painter().galley(pos2(rect.left() + 48.0, rect.center().y - galley.size().y / 2.0), galley, TEXT);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, *on, text));
}

pub fn progress_bar(ui: &mut Ui, fraction: Option<f32>, width: f32) {
    let (rect, _) = ui.allocate_exact_size(vec2(width, 6.0), Sense::hover());
    ui.painter().rect_filled(rect, CornerRadius::same(3), HOVER);
    let bar = match fraction {
        Some(f) => Rect::from_min_size(rect.min, vec2(rect.width() * f.clamp(0.0, 1.0), rect.height())),
        None => {
            // Unknown length: a block that travels along the track.
            let t = (ui.input(|i| i.time) * 0.7).fract() as f32;
            let w = rect.width() * 0.28;
            let x = rect.left() - w + (rect.width() + w) * t;
            ui.ctx().request_repaint();
            Rect::from_min_max(pos2(x.max(rect.left()), rect.top()), pos2((x + w).min(rect.right()), rect.bottom()))
        }
    };
    ui.painter().rect_filled(bar, CornerRadius::same(3), theme::MINT);
}
