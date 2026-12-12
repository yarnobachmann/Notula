//! Minutes as a readable document, with a plain Markdown editor behind the pencil.

use crate::model;
use super::widgets::{self, Kind};
use super::{page_header, theme::*, App, Busy, Page};
use eframe::egui::{self, vec2, CornerRadius, Frame, Margin, Sense, Ui};

pub fn show(app: &mut App, ui: &mut Ui) {
    let has_notes = !app.session.notes.is_empty();
    page_header(ui, "Notulen", "Een concept: controleer elk punt aan de hand van het citaat", |ui| {
        if widgets::button(ui, icon::DOWNLOAD, "Exporteren", Kind::Secondary, has_notes && app.busy.is_none(), 0.0).clicked() {
            app.export();
        }
        let (glyph, text) = if app.editing_notes { (icon::CHECK, "Klaar") } else { (icon::EDIT, "Bewerken") };
        if widgets::button(ui, glyph, text, Kind::Secondary, has_notes && app.busy.is_none(), 0.0).clicked() {
            app.editing_notes = !app.editing_notes;
            if !app.editing_notes {
                app.save();
            }
        }
        let again = if has_notes { "Opnieuw" } else { "Maak notulen" };
        let ready = app.idle() && !app.session.segments.is_empty();
        if widgets::button(ui, "", again, Kind::Primary, ready, 0.0)
            .on_hover_text("Maakt (nieuwe) conceptnotulen van de transcriptie")
            .clicked()
        {
            app.make_notes();
        }
    });

    if app.busy == Some(Busy::Notes) {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.25);
            ui.spinner();
            ui.label(egui::RichText::new(&app.status).font(bold(18.0)).color(TEXT));
            widgets::muted(ui, "Qwen leest de transcriptie op deze pc, dit kan een paar minuten duren");
        });
        return;
    }
    if !has_notes {
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.22);
            ui.label(egui::RichText::new("Nog geen notulen").font(bold(20.0)).color(TEXT));
            widgets::muted(ui, "Samenvatting, besluiten en actiepunten verschijnen hier na de transcriptie");
        });
        return;
    }

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        if app.editing_notes {
            widgets::card(ui, |ui| {
                ui.add(egui::TextEdit::multiline(&mut app.session.notes)
                    .font(mono(14.0))
                    .desired_width(f32::INFINITY)
                    .desired_rows(24)
                    .margin(vec2(12.0, 10.0)));
            });
            return;
        }
        let mut jump = None;
        widgets::card(ui, |ui| {
            for line in app.session.notes.lines() {
                let text = line.trim_start();
                if let Some(rest) = text.strip_prefix("# ") {
                    ui.add(egui::Label::new(egui::RichText::new(rest).font(bold(20.0)).color(TEXT)).wrap());
                } else if let Some(rest) = text.strip_prefix("## ") {
                    ui.add_space(16.0);
                    ui.label(egui::RichText::new(rest).font(bold(16.0)).color(TEXT));
                } else if let Some(rest) = text.strip_prefix("- ") {
                    ui.horizontal_top(|ui| {
                        let (dot, _) = ui.allocate_exact_size(vec2(8.0, 20.0), Sense::hover());
                        ui.painter().circle_filled(dot.center(), 2.0, MUTED);
                        ui.add(egui::Label::new(egui::RichText::new(rest).font(font(16.0)).color(TEXT)).wrap().selectable(true));
                    });
                } else if let Some(rest) = text.strip_prefix("> ") {
                    ui.horizontal_top(|ui| {
                        ui.add_space(18.0);
                        let source = rest.strip_prefix('[').and_then(|r| r.split(" ·").next()).unwrap_or("");
                        let quote = Frame::new()
                            .inner_margin(Margin { left: 12, right: 0, top: 0, bottom: 4 })
                            .show(ui, |ui| {
                                ui.add(egui::Label::new(egui::RichText::new(shown_quote(rest)).font(font(12.0)).color(MUTED)).wrap());
                            })
                            .response;
                        let mark = egui::Rect::from_min_size(quote.rect.min, vec2(3.0, quote.rect.height() - 4.0));
                        ui.painter().rect_filled(mark, CornerRadius::same(2), track_color(source));
                        let response = quote.interact(Sense::click());
                        if response.on_hover_text("Naar deze regel in de transcriptie").on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            jump = quote_time(rest);
                        }
                    });
                } else if !text.is_empty() {
                    ui.add(egui::Label::new(egui::RichText::new(text).color(MUTED)).wrap().selectable(true));
                }
            }
        });
        if let Some(seconds) = jump {
            app.scroll_to_line = app.session.segments.iter().position(|s| (s.start - seconds).abs() < 0.1);
            app.search.clear();
            app.page = Page::Transcript;
        }
    });
}

/// `[meeting · 2.2 s] text` reads as `Vergadering 00:00:02  text`.
fn shown_quote(line: &str) -> String {
    let parts = line.strip_prefix('[').and_then(|l| l.split_once("] "));
    match (parts, quote_time(line)) {
        (Some((head, text)), Some(at)) => {
            let who = if head.starts_with("mic") { "Jij" } else { "Vergadering" };
            format!("{who} {}  {text}", model::clock(at))
        }
        _ => line.to_string(),
    }
}

/// The time from a quote line such as `[meeting · 12.0 s] …`.
fn quote_time(line: &str) -> Option<f64> {
    let head = line.strip_prefix('[')?.split(']').next()?;
    head.rsplit('·').next()?.trim().strip_suffix(" s")?.parse().ok()
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_time_in_a_quote_line() {
        assert_eq!(super::quote_time("[meeting · 12.5 s] Zo is het"), Some(12.5));
        assert_eq!(super::quote_time("gewone tekst"), None);
    }
}
