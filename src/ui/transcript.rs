//! The transcript timeline, with speaker review beside it.

use super::widgets::{self, Kind};
use super::{page_header, theme::*, App, Busy, Page};
use crate::engine::pipeline::{self, PREVIEW};
use crate::model;
use eframe::egui::{self, vec2, CornerRadius, Frame, Margin, Sense, Ui};
use std::sync::mpsc::{channel, Receiver};

/// The line whose speaker is being checked.
pub struct Review {
    index: usize,
    name: String,
    whole_group: bool,
    frame: Option<egui::TextureHandle>,
    loading: Option<Receiver<Option<Vec<u8>>>>,
}

const VIDEO: [&str; 6] = ["mp4", "mkv", "mov", "webm", "avi", "m4v"];

fn open_review(app: &mut App, ctx: &egui::Context, index: usize) {
    let Some(row) = app.session.segments.get(index) else { return };
    let mut review = Review {
        index,
        name: row.speaker_name.clone().unwrap_or_default(),
        whole_group: row.speaker.is_some(),
        frame: None,
        loading: None,
    };
    let media = app.session.media.get(&row.source).map(std::path::PathBuf::from);
    if let Some(path) = media.filter(|p| {
        p.extension().and_then(|e| e.to_str()).is_some_and(|e| VIDEO.contains(&e.to_lowercase().as_str()))
    }) {
        let (tx, rx) = channel();
        let at = (row.start + row.end) / 2.0;
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(pipeline::video_frame(&path, at));
            ctx.request_repaint();
        });
        review.loading = Some(rx);
    }
    app.review = Some(review);
}

/// Plays one line from the source audio, when that is still available.
fn play(app: &App, index: usize) {
    let Some(row) = app.session.segments.get(index) else { return };
    let source = row.source.split('+').next().unwrap_or("");
    let Some(path) = app.session.media.get(source).map(std::path::PathBuf::from) else { return };
    let (start, end) = (row.start, row.end);
    std::thread::spawn(move || {
        use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
        if let Some(wav) = pipeline::clip(&path, start, end) {
            // SAFETY: the buffer holds a complete WAV and outlives this synchronous call.
            unsafe {
                PlaySoundW(wav.as_ptr().cast(), std::ptr::null_mut(), SND_MEMORY | SND_SYNC | SND_NODEFAULT);
            }
        }
    });
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let has_text = !app.session.segments.is_empty();
    let title = if app.session.title.is_empty() { "Transcriptie".to_string() } else { app.session.title.clone() };
    page_header(ui, &title, "Klik op een spreker om de naam te bevestigen", |ui| {
        if widgets::button(ui, icon::DOWNLOAD, "Exporteren", Kind::Secondary, has_text && app.busy.is_none(), 0.0).clicked() {
            app.export();
        }
        if widgets::button(ui, "", "Maak notulen", Kind::Primary, has_text && app.idle(), 0.0).clicked() {
            app.make_notes();
        }
        if !app.session.pending.is_empty()
            && app.idle()
            && widgets::icon_button(ui, icon::REFRESH, "Opname opnieuw verwerken", true).clicked()
        {
            app.finalize();
        }
    });

    if !has_text {
        empty(app, ui);
        return;
    }

    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(icon::SEARCH).font(icons(14.0)).color(MUTED));
        ui.add(egui::TextEdit::singleline(&mut app.search).hint_text("Zoek in de transcriptie").desired_width(300.0).margin(vec2(10.0, 7.0)));
        ui.label(egui::RichText::new(format!("{} regels", app.session.segments.len())).small().color(FAINT));
    });
    ui.add_space(4.0);

    if app.review.is_some() {
        egui::Panel::right("review")
            .exact_size(330.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(Frame::new().inner_margin(Margin { left: 14, ..Default::default() }))
            .show(ui, |ui| review_panel(app, ui));
    }
    timeline(app, ui);
}

fn empty(app: &mut App, ui: &mut Ui) {
    ui.vertical_centered(|ui| {
        ui.add_space(ui.available_height() * 0.22);
        let busy = app.busy == Some(Busy::Transcribing);
        let text = if busy {
            "Bezig met transcriberen…"
        } else if app.recorder.is_some() {
            "Luistert…"
        } else {
            "Nog geen transcriptie"
        };
        ui.label(egui::RichText::new(text).font(bold(20.0)).color(TEXT));
        if app.idle() {
            widgets::muted(ui, "Start een opname of sleep een audio- of videobestand in dit venster");
            ui.add_space(8.0);
            if widgets::button(ui, icon::MIC, "Naar opname", Kind::Primary, true, 0.0).clicked() {
                app.page = Page::Record;
            }
        }
    });
}

fn timeline(app: &mut App, ui: &mut Ui) {
    let needle = app.search.to_lowercase();
    let mut open = None;
    let mut listen = None;
    let jump = app.scroll_to_line.take();
    // With a single imported file its name is already the page title; repeating it per line is noise.
    let first = app.session.segments.first().map(|s| s.source.clone()).unwrap_or_default();
    let one_file = !matches!(first.as_str(), "mic" | "meeting" | "mic+meeting")
        && app.session.segments.iter().all(|s| s.source == first);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .stick_to_bottom(app.recorder.is_some())
        .show(ui, |ui| {
            for (i, row) in app.session.segments.iter().enumerate() {
                let label = row.label();
                if !needle.is_empty() && !row.text.to_lowercase().contains(&needle) && !label.to_lowercase().contains(&needle) {
                    continue;
                }
                let color = track_color(&row.source);
                let selected = app.review.as_ref().is_some_and(|r| r.index == i);
                let short = match row.speaker_name.as_deref().or(row.speaker.as_deref()) {
                    Some(who) if one_file => who,
                    None if one_file => "Onbekend",
                    _ => label.as_str(),
                };
                let background = ui.painter().add(egui::Shape::Noop);
                let response = Frame::new()
                    .inner_margin(Margin::symmetric(8, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal_top(|ui| {
                            ui.add_sized(vec2(64.0, 20.0), egui::Label::new(egui::RichText::new(model::clock(row.start)).font(mono(12.0)).color(FAINT)));
                            // Room for the track mark, painted once the row height is known.
                            ui.add_space(20.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 4.0;
                                ui.horizontal(|ui| {
                                    let name = egui::Label::new(egui::RichText::new(short).font(bold(14.0)).color(MUTED)).sense(Sense::click());
                                    if ui.add(name).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                        open = Some(i);
                                    }
                                    let source = row.source.split('+').next().unwrap_or("");
                                    if app.session.media.contains_key(source) {
                                        let button = egui::Button::new(egui::RichText::new(icon::PLAY).font(icons(12.0)).color(MUTED)).frame(false);
                                        if ui.add(button).on_hover_text("Fragment beluisteren").clicked() {
                                            listen = Some(i);
                                        }
                                    }
                                });
                                ui.add(egui::Label::new(egui::RichText::new(&row.text).font(font(16.0)).color(TEXT)).wrap().selectable(true));
                            });
                        });
                    })
                    .response;
                let area = response.rect;
                let mark = egui::Rect::from_min_size(area.min + vec2(88.0, 12.0), vec2(3.0, area.height() - 24.0));
                ui.painter().rect_filled(mark, CornerRadius::same(2), color);
                if selected || ui.rect_contains_pointer(area) {
                    let fill = if selected { RAISED } else { CARD };
                    ui.painter().set(background, egui::Shape::rect_filled(area, CornerRadius::same(8), fill));
                }
                if jump == Some(i) {
                    response.scroll_to_me(Some(egui::Align::Center));
                }
            }
        });
    if let Some(i) = listen {
        play(app, i);
    }
    if let Some(i) = open {
        open_review(app, ui.ctx(), i);
    }
}

fn review_panel(app: &mut App, ui: &mut Ui) {
    let Some(mut review) = app.review.take() else { return };
    let Some(row) = app.session.segments.get(review.index).cloned() else { return };
    if let Some(rx) = &review.loading {
        if let Ok(pixels) = rx.try_recv() {
            review.frame = pixels.map(|p| {
                let image = egui::ColorImage::from_rgba_unmultiplied([PREVIEW.0, PREVIEW.1], &p);
                ui.ctx().load_texture("frame", image, Default::default())
            });
            review.loading = None;
        }
    }
    let mut close = false;
    let mut apply = false;
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::heading(ui, "Spreker");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                close = widgets::icon_button(ui, icon::CLOSE, "Sluiten", true).clicked();
            });
        });
        ui.label(egui::RichText::new(format!("{} · {}", model::clock(row.start), row.label())).small().color(MUTED));
        ui.add(egui::Label::new(egui::RichText::new(format!("“{}”", row.text)).color(TEXT)).wrap());
        if let Some(frame) = &review.frame {
            let width = ui.available_width();
            ui.add(egui::Image::new(frame).fit_to_exact_size(vec2(width, width * 9.0 / 16.0)).corner_radius(CornerRadius::same(10)));
        } else if review.loading.is_some() {
            widgets::muted(ui, "Videobeeld laden…");
        }
        if app.session.media.contains_key(row.source.split('+').next().unwrap_or("")) {
            if widgets::button(ui, icon::PLAY, "Fragment beluisteren", Kind::Secondary, true, ui.available_width()).clicked() {
                play(app, review.index);
            }
        } else {
            ui.add(egui::Label::new(egui::RichText::new("Zet “Audio bewaren” aan om fragmenten terug te luisteren").small().color(FAINT)).wrap());
        }
        widgets::caption(ui, "Bevestigde naam");
        let edit = ui.add(egui::TextEdit::singleline(&mut review.name).char_limit(100).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
        if row.speaker.is_some() {
            widgets::toggle(ui, &mut review.whole_group, "Hele stemgroep bijwerken", true);
        }
        let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let ready = !review.name.trim().is_empty() && app.busy.is_none();
        apply = widgets::button(ui, icon::CHECK, "Naam bevestigen", Kind::Primary, ready, ui.available_width()).clicked() || (enter && ready);
        ui.allocate_exact_size(vec2(1.0, 1.0), Sense::hover());
    });
    if apply {
        let name = review.name.trim().to_string();
        for (i, other) in app.session.segments.iter_mut().enumerate() {
            let same_group = review.whole_group && row.speaker.is_some() && other.source == row.source && other.speaker == row.speaker;
            if i == review.index || same_group {
                other.speaker_name = Some(name.clone());
            }
        }
        app.save();
        app.toast("Sprekernaam opgeslagen", false);
    } else if !close {
        app.review = Some(review);
    }
}
