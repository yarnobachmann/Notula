//! Earlier sessions from Documents\Notula-opnames.

use super::widgets::{self, Kind};
use super::{page_header, sessions_dir, theme::*, App};
use crate::engine;
use crate::model::SessionFile;
use eframe::egui::{self, Ui};
use std::path::PathBuf;

struct Entry {
    dir: PathBuf,
    title: String,
    when: String,
    detail: String,
}

#[derive(Default)]
pub struct Library {
    entries: Vec<Entry>,
    loaded: bool,
}

impl Library {
    pub fn refresh(&mut self) {
        self.loaded = true;
        self.entries = std::fs::read_dir(sessions_dir())
            .into_iter()
            .flatten()
            .flatten()
            .filter(|e| e.path().is_dir())
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let file = std::fs::read_to_string(e.path().join("resultaat.json"))
                    .ok()
                    .and_then(|t| serde_json::from_str::<SessionFile>(t.trim_start_matches('\u{feff}')).ok());
                if file.is_none() && !e.path().join("transcript.txt").is_file() {
                    return None;
                }
                // Folder names are `yyyy-MM-dd_HH-mm-ss_title`.
                let when = match (name.get(0..10), name.get(11..16)) {
                    (Some(d), Some(t)) => format!("{d}  {}", t.replace('-', ":")),
                    _ => name.clone(),
                };
                let fallback = name.get(20..).unwrap_or(&name).to_string();
                let (title, detail) = match file {
                    Some(f) => (
                        if f.title.is_empty() { fallback } else { f.title },
                        format!("{} regels{}", f.transcript.len(), if f.notes_markdown.is_empty() { "" } else { " · notulen" }),
                    ),
                    None => (fallback, "alleen tekstbestanden".into()),
                };
                Some(Entry { dir: e.path(), title, when, detail })
            })
            .collect();
        self.entries.sort_by(|a, b| b.dir.cmp(&a.dir));
    }
}

pub fn show(app: &mut App, ui: &mut Ui) {
    if !app.library.loaded {
        app.library.refresh();
    }
    page_header(ui, "Bibliotheek", "Eerdere vergaderingen op deze pc", |ui| {
        if widgets::button(ui, icon::FOLDER, "Map openen", Kind::Secondary, true, 0.0).clicked() {
            let _ = std::fs::create_dir_all(sessions_dir());
            let _ = engine::command("explorer.exe").arg(sessions_dir()).spawn();
        }
        if widgets::icon_button(ui, icon::REFRESH, "Vernieuwen", true).clicked() {
            app.library.refresh();
        }
    });
    if app.library.entries.is_empty() {
        widgets::muted(ui, "Nog niets opgenomen");
        return;
    }
    let idle = app.idle();
    let mut open = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for entry in &app.library.entries {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.set_width((ui.available_width() - 120.0).max(100.0));
                    ui.add(egui::Label::new(egui::RichText::new(&entry.title).font(bold(14.0)).color(TEXT)).truncate());
                    ui.label(egui::RichText::new(format!("{}  ·  {}", entry.when, entry.detail)).small().color(MUTED));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::button(ui, "", "Openen", Kind::Secondary, idle, 96.0).clicked() {
                        open = Some(entry.dir.clone());
                    }
                });
            });
            ui.separator();
        }
    });
    if let Some(dir) = open {
        app.open_session(&dir);
    }
}
