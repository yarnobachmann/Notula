//! Setup: shows what this PC is missing and installs it.

use super::widgets::{self, Kind};
use super::{page_header, theme::*, App, Busy};
use crate::engine::setup::{self, Component, MODELS};
use crate::engine::speech::Language;
use eframe::egui::{self, Ui};

fn size_text(mb: u32) -> String {
    if mb >= 1000 {
        format!("{:.1} GB", mb as f32 / 1000.0)
    } else {
        format!("{mb} MB")
    }
}

/// One component: what it is for, its state and its install button.
fn row(app: &mut App, ui: &mut Ui, component: Component, about: &str) {
    let ready = setup::installed(component);
    let active = app.installing.first() == Some(&component);
    let queued = app.installing.contains(&component);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - 190.0).max(120.0));
            ui.label(egui::RichText::new(setup::label(component)).font(bold(14.0)).color(TEXT));
            ui.add(egui::Label::new(egui::RichText::new(about).small().color(MUTED)).wrap());
            if active {
                widgets::progress_bar(ui, app.fraction, ui.available_width());
                ui.label(egui::RichText::new(&app.status).small().color(MINT));
            }
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ready {
                ui.label(egui::RichText::new("Geïnstalleerd").small().color(MUTED));
            } else if queued {
                ui.label(egui::RichText::new(if active { "Bezig…" } else { "In de wachtrij" }).small().color(TEXT));
            } else {
                let text = format!("Installeer · {}", size_text(setup::size_mb(component)));
                if widgets::button(ui, "", &text, Kind::Secondary, app.idle(), 172.0).clicked() {
                    app.install(vec![component]);
                }
            }
        });
    });
    ui.add_space(4.0);
}

pub fn show(app: &mut App, ui: &mut Ui) {
    let missing = app.missing.clone();
    let (title, subtitle) = if missing.is_empty() {
        ("Instellingen", "Alles staat klaar op deze pc")
    } else {
        ("Even klaarzetten", "Notula installeert zelf wat ontbreekt. Daarna werkt alles offline.")
    };
    page_header(ui, title, subtitle, |_| {});

    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        if !missing.is_empty() {
            widgets::card(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width((ui.available_width() - 220.0).max(160.0));
                        let total: u32 = missing.iter().map(|c| setup::size_mb(*c)).sum();
                        let count = if missing.len() == 1 { "1 onderdeel".into() } else { format!("{} onderdelen", missing.len()) };
                        ui.label(egui::RichText::new(format!("{count} te installeren")).font(bold(16.0)).color(TEXT));
                        let names: Vec<_> = missing.iter().map(|c| setup::label(*c)).collect();
                        ui.add(egui::Label::new(egui::RichText::new(format!("{} · ongeveer {}", names.join(", "), size_text(total))).color(MUTED)).wrap());
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let busy = app.busy == Some(Busy::Installing);
                        let text = if busy { "Bezig…" } else { "Alles installeren" };
                        if widgets::button(ui, icon::DOWNLOAD, text, Kind::Primary, app.idle(), 190.0).clicked() {
                            app.install(missing.clone());
                        }
                    });
                });
                ui.add(egui::Label::new(egui::RichText::new("Downloads komen van GitHub, Hugging Face en Microsoft. Je audio en tekst verlaten deze pc nooit.").small().color(FAINT)).wrap());
            });
        }

        {
            widgets::section(ui, "Spraak naar tekst");
            row(app, ui, Component::VcRuntime, "Nodig om de spraak- en notulenprogramma's te starten");
            row(app, ui, Component::SpeechEngine, "Zet spraak om in tekst, op de processor");
            if setup::has_nvidia() {
                row(app, ui, Component::SpeechEngineGpu, "Optioneel, transcriberen op je NVIDIA-videokaart");
            }
            ui.separator();
            for info in &MODELS {
                row(app, ui, Component::Model(info.key), info.hint);
            }
            ui.separator();
            ui.columns(2, |columns| {
                widgets::caption(&mut columns[0], "Actief model");
                let installed = setup::installed_models();
                let current = setup::model(&app.prefs.model).map_or("Installeer eerst een model", |m| m.name);
                egui::ComboBox::from_id_salt("model")
                    .width(columns[0].available_width())
                    .selected_text(current)
                    .show_ui(&mut columns[0], |ui| {
                        for m in installed {
                            ui.selectable_value(&mut app.prefs.model, m.key.to_string(), m.name);
                        }
                    });
                widgets::caption(&mut columns[1], "Taal en vertaling");
                let selected = app.prefs.language.min(Language::ALL.len() - 1);
                egui::ComboBox::from_id_salt("language")
                    .width(columns[1].available_width())
                    .selected_text(Language::ALL[selected].1)
                    .show_ui(&mut columns[1], |ui| {
                        for (i, (_, name)) in Language::ALL.iter().enumerate() {
                            ui.selectable_value(&mut app.prefs.language, i, *name);
                        }
                    });
            });
        }

        {
            widgets::section(ui, "Sprekers en bestanden");
            row(app, ui, Component::Speakers, "Herkent verschillende stemmen na de opname");
            row(app, ui, Component::Ffmpeg, "Opent mp3, m4a, mp4 en andere formaten");
            let ready = setup::installed(Component::Speakers);
            widgets::toggle(ui, &mut app.prefs.diarize, "Sprekers groeperen", ready);
        }

        {
            widgets::section(ui, "Conceptnotulen");
            row(app, ui, Component::Notes, "Qwen schrijft samenvatting, besluiten en acties, met citaten");
        }

        {
            widgets::section(ui, "Notula op deze pc");
            ui.horizontal(|ui| {
                let installed = setup::app_installed();
                widgets::muted(ui, if installed { "Notula staat in het Startmenu" } else { "Zet Notula in het Startmenu" });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let text = if installed { "Bijwerken" } else { "Toevoegen aan Startmenu" };
                    if widgets::button(ui, "", text, Kind::Secondary, app.idle(), 0.0).clicked() {
                        match setup::install_app() {
                            Ok(()) => app.toast("Notula staat in het Startmenu", false),
                            Err(e) => app.toast(e, true),
                        }
                    }
                });
            });
        }
    });
}
