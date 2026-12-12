//! The recording page: a live two-sided waveform with the one big button under it.

use super::widgets::{self, Kind};
use super::{page_header, theme::*, App, Page};
use crate::audio::Endpoint;
use crate::engine::{self, setup};
use crate::model;
use eframe::egui::{self, pos2, vec2, Align2, CornerRadius, Rect, Sense, Stroke, Ui};

pub fn show(app: &mut App, ui: &mut Ui) {
    let recording = app.recorder.is_some();
    let (title, subtitle) = if recording {
        ("Aan het opnemen", "De eerste tekst verschijnt na ongeveer 10 seconden")
    } else {
        ("Nieuwe opname", "Je microfoon en het geluid van de pc, elk op een eigen spoor")
    };
    page_header(ui, title, subtitle, |_| {});
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        stage(app, ui);
        ui.add_space(6.0);
        if recording {
            live_text(app, ui);
        } else {
            ui.columns(2, |columns| {
                sources(app, &mut columns[0]);
                meeting(app, &mut columns[1]);
            });
            ui.add_space(6.0);
            drop_zone(app, ui);
        }
    });
}

fn stage(app: &mut App, ui: &mut Ui) {
    let recording = app.recorder.is_some();
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 214.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, CornerRadius::same(12), RAIL);

    // Waveform: you above the line, the meeting below it.
    let mid = rect.top() + 74.0;
    let step = 7.0;
    let count = ((rect.width() - 56.0) / step).max(0.0) as usize;
    // One track line each, so both colours are there before anyone speaks.
    for (y, color) in [(mid - 2.0, MINT), (mid + 2.0, SAND)] {
        painter.line_segment(
            [pos2(rect.left() + 28.0, y), pos2(rect.right() - 28.0, y)],
            Stroke::new(2.0, color.gamma_multiply(0.45)),
        );
    }
    if recording {
        for i in 0..count {
            let x = rect.left() + 28.0 + i as f32 * step + 2.0;
            let age = count - 1 - i;
            let Some(at) = app.wave.len().checked_sub(age + 1) else { continue };
            let (mic, meet) = (app.wave[at].0.sqrt(), app.wave[at].1.sqrt());
            let fade = 0.25 + 0.75 * (i as f32 / count as f32);
            if mic > 0.06 {
                painter.line_segment([pos2(x, mid - 2.0), pos2(x, mid - 3.0 - mic * 52.0)], Stroke::new(3.0, MINT.gamma_multiply(fade)));
            }
            if meet > 0.06 {
                painter.line_segment([pos2(x, mid + 2.0), pos2(x, mid + 3.0 + meet * 46.0)], Stroke::new(3.0, SAND.gamma_multiply(fade)));
            }
        }
    }
    for (x, color, name) in [(0.0, MINT, "Jij"), (52.0, SAND, "Vergadering")] {
        let at = pos2(rect.left() + 26.0 + x, rect.top() + 18.0);
        painter.circle_filled(at, 4.0, color);
        painter.text(at + vec2(10.0, 0.0), Align2::LEFT_CENTER, name, font(12.0), MUTED);
    }

    // Record button and timer.
    let center = pos2(rect.center().x, rect.bottom() - 48.0);
    let ready = app.can_transcribe() && app.busy.is_none() && !app.devices.inputs.is_empty() && !app.devices.outputs.is_empty();
    let enabled = recording || ready;
    let button = Rect::from_center_size(center, vec2(72.0, 72.0));
    let response = ui.interact(button, ui.scope_id().with("record"), if enabled { Sense::click() } else { Sense::hover() });
    let hover = ui.ctx().animate_bool_with_time(response.id, enabled && response.hovered(), 0.12);
    if recording {
        let level = app.wave.back().map_or(0.0, |w| w.0.max(w.1)).sqrt();
        painter.circle_filled(center, 36.0 + level * 9.0, CORAL.gamma_multiply(0.22));
    }
    let ring = if !enabled { FAINT } else if recording { CORAL } else { MINT };
    painter.circle_stroke(center, 33.0, Stroke::new(2.0, ring));
    if recording {
        painter.rect_filled(Rect::from_center_size(center, vec2(22.0, 22.0)), CornerRadius::same(5), CORAL);
    } else {
        painter.circle_filled(center, 25.0 + hover * 3.0, if enabled { MINT } else { RAISED });
        painter.text(center, Align2::CENTER_CENTER, icon::MIC, icons(22.0), if enabled { RAIL } else { FAINT });
    }
    if response.has_focus() {
        painter.circle_stroke(center, 38.0, Stroke::new(1.5, TEXT));
    }
    let name = if recording { "Stop en verwerk" } else { "Start opname" };
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    let time_text = if recording { model::clock(app.started.elapsed().as_secs_f64()) } else { "00:00:00".into() };
    painter.text(center - vec2(62.0, 0.0), Align2::RIGHT_CENTER, time_text, mono(28.0), if recording { TEXT } else { FAINT });
    let hint = if enabled { name } else if app.busy.is_some() { "Even geduld…" } else { "Eerst installeren →" };
    painter.text(center + vec2(62.0, 0.0), Align2::LEFT_CENTER, hint, bold(14.0), if enabled { TEXT } else { SAND });
    if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        if recording {
            app.stop_recording();
        } else {
            app.start_recording();
        }
    }
    if !enabled && app.busy.is_none() {
        let link = Rect::from_min_size(center + vec2(50.0, -18.0), vec2(180.0, 36.0));
        if ui.interact(link, ui.scope_id().with("to-settings"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            app.page = Page::Settings;
        }
    }
}

fn device_picker(ui: &mut Ui, id: &str, list: &[Endpoint], selected: &mut String) {
    let current = list.iter().find(|e| &e.id == selected).map_or("Geen apparaat gevonden", |e| e.name.as_str());
    egui::ComboBox::from_id_salt(id)
        .width(ui.available_width())
        .truncate()
        .selected_text(current)
        .show_ui(ui, |ui| {
            for e in list {
                let name = if e.is_default { format!("{}  ·  standaard", e.name) } else { e.name.clone() };
                ui.selectable_value(selected, e.id.clone(), name);
            }
        });
}

fn sources(app: &mut App, ui: &mut Ui) {
    widgets::card(ui, |ui| {
        ui.set_min_height(212.0);
        ui.horizontal(|ui| {
            widgets::heading(ui, "Audiobronnen");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::icon_button(ui, icon::REFRESH, "Audioapparaten vernieuwen", true).clicked() {
                    app.refresh_devices();
                }
            });
        });
        widgets::caption(ui, "Microfoon");
        device_picker(ui, "mic", &app.devices.inputs, &mut app.prefs.microphone);
        widgets::caption(ui, "Pc-geluid");
        device_picker(ui, "out", &app.devices.outputs, &mut app.prefs.output);
        ui.add(egui::Label::new(egui::RichText::new("Neemt alle audio van deze uitvoer op, gebruik een headset").small().color(FAINT)).wrap());
    });
}

fn meeting(app: &mut App, ui: &mut Ui) {
    widgets::card(ui, |ui| {
        ui.set_min_height(212.0);
        ui.horizontal(|ui| {
            widgets::heading(ui, "Vergadering");
            ui.allocate_exact_size(vec2(0.0, 38.0), Sense::hover());
        });
        widgets::caption(ui, "Naam");
        ui.add(egui::TextEdit::singleline(&mut app.title_input).desired_width(f32::INFINITY).margin(vec2(10.0, 8.0)));
        widgets::caption(ui, "Teams-link (optioneel)");
        ui.horizontal(|ui| {
            let width = ui.available_width() - 48.0;
            ui.add(egui::TextEdit::singleline(&mut app.meeting_link).hint_text("https://teams.microsoft.com/…").desired_width(width).margin(vec2(10.0, 8.0)));
            let ready = !app.meeting_link.trim().is_empty();
            if widgets::icon_button(ui, icon::LINK, "Openen in de browser (deelnemen doe je zelf)", ready).clicked() {
                open_link(app);
            }
        });
        widgets::toggle(ui, &mut app.prefs.keep_audio, "Audio bewaren na verwerking", true);
    });
}

fn open_link(app: &mut App) {
    let link = app.meeting_link.trim().to_string();
    if !(link.starts_with("https://") || link.starts_with("http://")) || link.chars().any(|c| c.is_whitespace() || c == '"') {
        app.toast("Vul een geldige link in die begint met https://", true);
        return;
    }
    let chrome = ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|base| std::path::PathBuf::from(base).join("Google\\Chrome\\Application\\chrome.exe"))
        .find(|p| p.is_file());
    // Without Chrome the default browser opens the link.
    let result = match chrome {
        Some(chrome) => engine::command(chrome).arg(&link).spawn(),
        None => engine::command("rundll32.exe").arg("url.dll,FileProtocolHandler").arg(&link).spawn(),
    };
    match result {
        Ok(_) => app.toast("Link geopend, deelnemen doe je zelf", false),
        Err(e) => app.toast(format!("Link openen mislukt: {e}"), true),
    }
}

fn drop_zone(app: &mut App, ui: &mut Ui) {
    let hovering = ui.input(|i| !i.raw.hovered_files.is_empty());
    ui.separator();
    {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width((ui.available_width() - 180.0).max(120.0));
                let text = if hovering { "Laat los om te transcriberen" } else { "Al een opname? Sleep audio of video hierheen" };
                ui.label(egui::RichText::new(text).font(bold(14.0)).color(if hovering { MINT } else { TEXT }));
                widgets::muted(ui, "Of kies meerdere bestanden met Ctrl+O");
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let ready = app.idle() && app.can_transcribe();
                if widgets::button(ui, "", "Bestanden kiezen", Kind::Secondary, ready, 0.0).clicked() {
                    app.pick_files();
                }
            });
        });
    }
    if !setup::installed(setup::Component::Ffmpeg) {
        ui.label(egui::RichText::new("Voor andere formaten dan WAV is FFmpeg nodig (Instellingen)").small().color(FAINT));
    }
}

fn live_text(app: &mut App, ui: &mut Ui) {
    widgets::card(ui, |ui| {
        widgets::heading(ui, "Live meelezen");
        if app.session.segments.is_empty() {
            widgets::muted(ui, "Luistert…");
        }
        let from = app.session.segments.len().saturating_sub(4);
        for segment in &app.session.segments[from..] {
            ui.horizontal_top(|ui| {
                ui.label(egui::RichText::new(model::clock(segment.start)).font(mono(12.0)).color(FAINT));
                let (mark, _) = ui.allocate_exact_size(vec2(3.0, 20.0), Sense::hover());
                ui.painter().rect_filled(mark, CornerRadius::same(2), track_color(&segment.source));
                ui.label(egui::RichText::new(segment.label()).font(bold(14.0)).color(MUTED));
                ui.add(egui::Label::new(egui::RichText::new(&segment.text).color(TEXT)).wrap());
            });
        }
    });
}
