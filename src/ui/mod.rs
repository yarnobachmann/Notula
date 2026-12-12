//! Application state and behaviour; the pages live in the sibling modules.

mod library;
mod notes;
mod record;
mod settings;
mod theme;
mod transcript;
mod widgets;

use crate::audio::{self, Devices, Recorder};
use crate::engine::pipeline::{Event, Job, Options, Pipeline};
use crate::engine::{self, setup, speech::Language};
use crate::model::{self, Minutes, Segment, SessionFile};
use eframe::egui::{self, pos2, vec2, Align2, CornerRadius, Frame, Margin, Rect, Sense, Stroke, StrokeKind, Ui};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Instant;
use theme::*;
use widgets::Kind;

#[derive(Clone, Copy, PartialEq)]
pub enum Page {
    Record,
    Transcript,
    Notes,
    Library,
    Settings,
}

#[derive(Clone, Copy, PartialEq)]
enum Busy {
    Transcribing,
    Notes,
    Installing,
}

#[derive(serde::Serialize, serde::Deserialize, Default)]
#[serde(default)]
struct Prefs {
    model: String,
    language: usize,
    diarize: bool,
    keep_audio: bool,
    microphone: String,
    output: String,
}

fn prefs_path() -> PathBuf {
    engine::root().join("settings.json")
}

pub fn sessions_dir() -> PathBuf {
    if let Some(dir) = std::env::var_os("NOTULA_SESSIONS_DIR").filter(|v| !v.is_empty()) {
        return PathBuf::from(dir);
    }
    let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
    // Ask Windows, because Documents is often moved into OneDrive.
    static DOCUMENTS: std::sync::OnceLock<Option<PathBuf>> = std::sync::OnceLock::new();
    DOCUMENTS
        .get_or_init(|| {
            let out = engine::command("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command",
                    "[Console]::OutputEncoding=[Text.Encoding]::UTF8; [Environment]::GetFolderPath('MyDocuments')"])
                .output()
                .ok()?;
            let path = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
            path.is_dir().then_some(path)
        })
        .clone()
        .unwrap_or_else(|| home.join("Documents"))
        .join("Notula-opnames")
}

#[derive(Default)]
struct Session {
    dir: Option<PathBuf>,
    title: String,
    segments: Vec<Segment>,
    media: BTreeMap<String, String>,
    minutes: Option<Minutes>,
    notes: String,
    /// Recorded tracks that still need their final pass (kept for a retry).
    pending: Vec<(PathBuf, &'static str)>,
}

impl Session {
    fn file(&self) -> SessionFile {
        SessionFile {
            title: self.title.clone(),
            minutes: self.minutes.clone(),
            notes_markdown: self.notes.clone(),
            transcript: self.segments.clone(),
            media: self.media.clone(),
        }
    }

    fn save(&self) -> Result<(), String> {
        let Some(dir) = &self.dir else { return Ok(()) };
        let write = |name: &str, text: String| {
            std::fs::write(dir.join(name), text).map_err(|e| format!("Opslaan mislukt: {e}"))
        };
        write("transcript.txt", model::transcript_text(&self.segments))?;
        write("resultaat.json", model::export("json", &self.file())?)?;
        if !self.notes.is_empty() {
            write("notulen.md", self.notes.clone())?;
        }
        Ok(())
    }
}

struct Toast {
    text: String,
    error: bool,
    since: Instant,
}

pub struct App {
    page: Page,
    pipeline: Pipeline,
    devices: Devices,
    prefs: Prefs,
    saved_prefs: String,
    meeting_link: String,
    title_input: String,
    session: Session,
    recorder: Option<Recorder>,
    started: Instant,
    wave: VecDeque<(f32, f32)>,
    wave_tick: Instant,
    busy: Option<Busy>,
    status: String,
    fraction: Option<f32>,
    installing: Vec<setup::Component>,
    toasts: Vec<Toast>,
    missing: Vec<setup::Component>,
    search: String,
    review: Option<transcript::Review>,
    editing_notes: bool,
    library: library::Library,
    scroll_to_line: Option<usize>,
    shot: Option<Shot>,
}

/// Development aid: `NOTULA_SHOT=<file.ppm>` saves one frame of a page and exits.
struct Shot {
    path: PathBuf,
    frames: u32,
    /// `NOTULA_SHOT_RECORD=<seconds>` records for that long first, through the normal buttons' code.
    record: Option<u64>,
    live_taken: bool,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::apply(&cc.egui_ctx);
        let ctx = cc.egui_ctx.clone();
        let pipeline = Pipeline::new(move || ctx.request_repaint());
        let prefs: Prefs = std::fs::read_to_string(prefs_path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Prefs { diarize: true, ..Default::default() });
        let mut app = App {
            page: Page::Record,
            pipeline,
            devices: Devices { inputs: vec![], outputs: vec![] },
            prefs,
            saved_prefs: String::new(),
            meeting_link: String::new(),
            title_input: "Teams-vergadering".into(),
            session: Session::default(),
            recorder: None,
            started: Instant::now(),
            wave: VecDeque::new(),
            wave_tick: Instant::now(),
            busy: None,
            status: "Klaar · alles blijft op deze pc".into(),
            fraction: None,
            installing: vec![],
            toasts: vec![],
            missing: setup::recommended(),
            search: String::new(),
            review: None,
            editing_notes: false,
            library: library::Library::default(),
            scroll_to_line: None,
            shot: None,
        };
        app.refresh_devices();
        app.refresh_models();
        let essential = |c: &setup::Component| {
            matches!(c, setup::Component::VcRuntime | setup::Component::SpeechEngine | setup::Component::Model(_))
        };
        if app.missing.iter().any(essential) {
            app.page = Page::Settings;
        }
        if let Some(path) = std::env::var_os("NOTULA_SHOT") {
            let record = std::env::var("NOTULA_SHOT_RECORD").ok().and_then(|v| v.parse().ok());
            app.shot = Some(Shot { path: path.into(), frames: 0, record, live_taken: false });
            if let Ok(page) = std::env::var("NOTULA_SHOT_PAGE") {
                app.page = match page.as_str() {
                    "transcript" => Page::Transcript,
                    "notes" => Page::Notes,
                    "library" => Page::Library,
                    "settings" => Page::Settings,
                    _ => Page::Record,
                };
            }
            if let Some(dir) = std::env::var_os("NOTULA_SHOT_SESSION") {
                let page = app.page;
                app.open_session(Path::new(&dir));
                app.page = page;
            }
        }
        app
    }

    fn refresh_devices(&mut self) {
        match audio::list_devices() {
            Ok(devices) => {
                let pick = |list: &[audio::Endpoint], wanted: &str| {
                    list.iter()
                        .find(|e| e.id == wanted)
                        .or_else(|| list.iter().find(|e| e.is_default))
                        .or_else(|| list.first())
                        .map(|e| e.id.clone())
                        .unwrap_or_default()
                };
                self.prefs.microphone = pick(&devices.inputs, &self.prefs.microphone);
                self.prefs.output = pick(&devices.outputs, &self.prefs.output);
                self.devices = devices;
            }
            Err(e) => self.toast(format!("Audioapparaten konden niet worden gelezen: {e}"), true),
        }
    }

    fn refresh_models(&mut self) {
        let models = setup::installed_models();
        if !models.iter().any(|m| m.key == self.prefs.model) {
            // Prefer the most capable model that stays fast enough on a CPU.
            self.prefs.model = ["small", "turbo", "tiny", "large"]
                .into_iter()
                .find(|key| models.iter().any(|m| m.key == *key))
                .unwrap_or("")
                .into();
        }
        self.missing = setup::recommended();
    }

    fn can_transcribe(&self) -> bool {
        setup::installed(setup::Component::SpeechEngine) && !self.prefs.model.is_empty()
    }

    fn idle(&self) -> bool {
        self.busy.is_none() && self.recorder.is_none()
    }

    fn options(&self) -> Options {
        Options {
            model: self.prefs.model.clone(),
            language: Language::ALL[self.prefs.language.min(Language::ALL.len() - 1)].0,
            diarize: self.prefs.diarize && setup::installed(setup::Component::Speakers),
        }
    }

    fn toast(&mut self, text: impl Into<String>, error: bool) {
        let text = text.into();
        self.status = text.clone();
        self.toasts.retain(|t| t.text != text);
        self.toasts.push(Toast { text, error, since: Instant::now() });
    }

    fn save(&mut self) {
        if let Err(e) = self.session.save() {
            self.toast(e, true);
        }
    }

    fn new_session(&mut self, title: &str, suffix: &str) -> Result<PathBuf, String> {
        let stamp = chrono::Local::now().format("%Y-%m-%d_%H-%M-%S");
        let dir = sessions_dir().join(format!("{stamp}_{}", model::safe_file_part(suffix)));
        std::fs::create_dir_all(&dir).map_err(|e| format!("Map maken mislukt: {e}"))?;
        self.session = Session { dir: Some(dir.clone()), title: title.into(), ..Default::default() };
        self.review = None;
        self.editing_notes = false;
        self.search.clear();
        Ok(dir)
    }

    fn start_recording(&mut self) {
        let title = match self.title_input.trim() {
            "" => "Vergadering".to_string(),
            t => t.to_string(),
        };
        let result = self.new_session(&title, &title).and_then(|dir| {
            let send = self.pipeline.live_sender(self.options());
            Recorder::start(&dir, &self.prefs.microphone, &self.prefs.output, send)
        });
        match result {
            Ok(recorder) => {
                self.recorder = Some(recorder);
                self.started = Instant::now();
                self.wave.clear();
                self.status = "Opname loopt · lokaal".into();
            }
            Err(e) => self.toast(e, true),
        }
    }

    fn stop_recording(&mut self) {
        let Some(mut recorder) = self.recorder.take() else { return };
        self.pipeline.end_live();
        match recorder.stop() {
            Ok(tracks) => {
                self.session.pending = tracks;
                self.finalize();
                self.page = Page::Transcript;
            }
            Err(e) => self.toast(format!("{e} De audio blijft bewaard."), true),
        }
    }

    fn finalize(&mut self) {
        self.busy = Some(Busy::Transcribing);
        self.status = "Eindtranscriptie verwerken".into();
        self.pipeline.send(Job::Finalize { options: self.options(), tracks: self.session.pending.clone() });
    }

    fn pick_files(&mut self) {
        if !self.idle() || !self.can_transcribe() {
            return;
        }
        let picked = rfd::FileDialog::new()
            .set_title("Audio- of videobestanden kiezen")
            .add_filter("Audio en video", &["wav", "mp3", "m4a", "aac", "flac", "ogg", "opus", "wma", "mp4", "mkv", "mov", "webm", "avi", "m4v"])
            .add_filter("Alle bestanden", &["*"])
            .pick_files();
        if let Some(paths) = picked {
            self.import(paths);
        }
    }

    fn import(&mut self, paths: Vec<PathBuf>) {
        if !self.idle() || !self.can_transcribe() || paths.is_empty() {
            return;
        }
        let title = match paths.as_slice() {
            [one] => one.file_stem().and_then(|s| s.to_str()).unwrap_or("Bestand").to_string(),
            many => format!("{} bestanden", many.len()),
        };
        match self.new_session(&title, "bestanden") {
            Ok(_) => {
                self.busy = Some(Busy::Transcribing);
                self.page = Page::Transcript;
                self.status = "Bestanden transcriberen".into();
                self.pipeline.send(Job::Files { options: self.options(), paths });
            }
            Err(e) => self.toast(e, true),
        }
    }

    fn make_notes(&mut self) {
        if !self.idle() || self.session.segments.is_empty() {
            return;
        }
        if !setup::installed(setup::Component::Notes) {
            self.toast("Installeer eerst Notulen bij Instellingen", true);
            self.page = Page::Settings;
            return;
        }
        self.busy = Some(Busy::Notes);
        self.editing_notes = false;
        self.pipeline.send(Job::Notes { segments: self.session.segments.clone() });
    }

    fn install(&mut self, components: Vec<setup::Component>) {
        if !self.idle() || components.is_empty() {
            return;
        }
        self.busy = Some(Busy::Installing);
        self.fraction = None;
        self.installing = components.clone();
        self.pipeline.send(Job::Install(components));
    }

    fn open_session(&mut self, dir: &Path) {
        let file = std::fs::read_to_string(dir.join("resultaat.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<SessionFile>(t.trim_start_matches('\u{feff}')).ok());
        let Some(file) = file else {
            // Older sessions only have text files; show them in Explorer.
            let _ = engine::command("explorer.exe").arg(dir).spawn();
            return;
        };
        self.session = Session {
            dir: Some(dir.to_path_buf()),
            title: file.title,
            segments: file.transcript,
            media: file.media,
            minutes: file.minutes,
            notes: file.notes_markdown,
            pending: vec![],
        };
        self.review = None;
        self.editing_notes = false;
        self.search.clear();
        self.page = if self.session.notes.is_empty() { Page::Transcript } else { Page::Notes };
    }

    fn export(&mut self) {
        let target = rfd::FileDialog::new()
            .set_title("Exporteren")
            .set_file_name(format!("{}.md", model::safe_file_part(&self.session.title)))
            .add_filter("Markdown", &["md"])
            .add_filter("Tekst", &["txt"])
            .add_filter("SubRip-ondertitels", &["srt"])
            .add_filter("WebVTT-ondertitels", &["vtt"])
            .add_filter("JSON", &["json"])
            .add_filter("HTML", &["html"])
            .save_file();
        let Some(path) = target else { return };
        let extension = path.extension().and_then(|e| e.to_str()).unwrap_or("md").to_lowercase();
        let result = model::export(&extension, &self.session.file()).and_then(|mut text| {
            if extension == "srt" {
                text.insert(0, '\u{feff}');
            }
            std::fs::write(&path, text).map_err(|e| e.to_string())
        });
        match result {
            Ok(()) => self.toast("Export opgeslagen", false),
            Err(e) => self.toast(format!("Export mislukt: {e}"), true),
        }
    }

    /// Removes recorded audio once its text is safely on disk.
    fn clean_audio(&mut self) {
        let Some(dir) = self.session.dir.clone() else { return };
        let keep = self.prefs.keep_audio;
        for entry in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let batch = (name.starts_with("mic-") || name.starts_with("meeting-")) && name.ends_with(".wav");
            let full = name == "microfoon.wav" || name == "pc-audio.wav";
            if batch || (full && !keep) {
                let _ = std::fs::remove_file(entry.path());
            }
        }
        if keep {
            for (path, source) in &self.session.pending {
                self.session.media.insert(source.to_string(), path.display().to_string());
            }
        }
        self.session.pending.clear();
    }

    fn handle_events(&mut self) {
        while let Ok(event) = self.pipeline.events.try_recv() {
            match event {
                Event::Live(rows) => {
                    self.session.segments.extend(rows);
                    self.session.segments.sort_by(|a, b| a.start.total_cmp(&b.start));
                }
                Event::Progress(text, fraction) => {
                    self.status = text;
                    self.fraction = fraction;
                }
                Event::Warning(text) => self.toast(text, true),
                Event::Transcript { segments, media } => {
                    let empty = segments.is_empty();
                    self.session.segments = segments;
                    self.session.media = media;
                    self.clean_audio_after_save();
                    self.busy = None;
                    if empty {
                        self.toast("Geen spraak herkend", false);
                    } else if setup::installed(setup::Component::Notes) {
                        self.make_notes();
                    } else {
                        self.toast("Transcriptie opgeslagen", false);
                    }
                }
                Event::Notes(minutes) => {
                    self.session.notes = minutes.to_markdown(&self.session.title);
                    self.session.minutes = Some(minutes);
                    self.busy = None;
                    self.save();
                    self.page = Page::Notes;
                    self.toast("Conceptnotulen opgeslagen", false);
                }
                Event::Installed => {
                    if !self.installing.is_empty() {
                        self.installing.remove(0);
                    }
                    self.refresh_models();
                }
                Event::Failed(message) => {
                    self.busy = None;
                    self.installing.clear();
                    self.refresh_models();
                    self.toast(message, true);
                }
            }
        }
        if self.busy == Some(Busy::Installing) && self.installing.is_empty() {
            self.busy = None;
            self.toast("Installatie voltooid", false);
        }
    }

    fn clean_audio_after_save(&mut self) {
        // Text first, audio second: a failed save keeps the recording.
        match self.session.save() {
            Ok(()) => {
                self.clean_audio();
                self.save();
            }
            Err(e) => self.toast(e, true),
        }
    }

    fn keep_prefs(&mut self) {
        let text = serde_json::to_string(&self.prefs).unwrap_or_default();
        if text != self.saved_prefs && self.shot.is_none() {
            let _ = std::fs::create_dir_all(engine::root());
            let _ = std::fs::write(prefs_path(), &text);
            self.saved_prefs = text;
        }
    }

    fn screenshot(&mut self, ctx: &egui::Context) {
        let Some(mut shot) = self.shot.take() else { return };
        ctx.request_repaint();
        shot.frames += 1;
        let mut finish = shot.frames == 40;
        if let Some(seconds) = shot.record {
            finish = false;
            if shot.frames == 5 {
                self.start_recording();
            } else if self.recorder.is_some() && self.started.elapsed().as_secs() >= seconds {
                if !shot.live_taken {
                    capture(ctx, shot.path.with_extension("live.ppm"), false);
                    shot.live_taken = true;
                } else if self.started.elapsed().as_secs() > seconds {
                    self.stop_recording();
                    shot.frames = 100;
                }
            } else if shot.frames > 130 && self.idle() {
                shot.record = None;
                shot.frames = 0;
                println!("status: {}", self.status);
            }
        }
        if finish {
            capture(ctx, shot.path.clone(), true);
        }
        self.shot = Some(shot);
    }

    fn title_bar(&mut self, ui: &mut Ui) {
        let rect = ui.max_rect();
        let drag = ui.interact(rect, ui.scope_id().with("drag"), Sense::click_and_drag());
        let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));
        if drag.drag_started_by(egui::PointerButton::Primary) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if drag.double_clicked() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Maximized(!maximized));
        }
        let buttons = [
            (icon::CLOSE, "Sluiten"),
            (if maximized { icon::RESTORE } else { icon::MAXIMIZE }, "Maximaliseren of herstellen"),
            (icon::MINIMIZE, "Minimaliseren"),
        ];
        for (i, (glyph, name)) in buttons.into_iter().enumerate() {
            let at = Rect::from_min_size(pos2(rect.right() - 46.0 * (i + 1) as f32, rect.top()), vec2(46.0, rect.height()));
            let response = ui.interact(at, ui.scope_id().with(name), Sense::click());
            if response.hovered() {
                ui.painter().rect_filled(at, 0.0, if i == 0 { CORAL } else { RAISED });
            }
            let ink = if i == 0 && response.hovered() { RAIL } else { MUTED };
            ui.painter().text(at.center(), Align2::CENTER_CENTER, glyph, icons(10.0), ink);
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
            if response.clicked() {
                ui.ctx().send_viewport_cmd(match i {
                    0 => egui::ViewportCommand::Close,
                    1 => egui::ViewportCommand::Maximized(!maximized),
                    _ => egui::ViewportCommand::Minimized(true),
                });
            }
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let full = ui.max_rect();
        let painter = ui.painter().clone();

        // Brand: five bars that move with the incoming audio.
        let level = self.wave.back().map_or(0.0, |w| w.0.max(w.1));
        let time = ui.input(|i| i.time) as f32;
        for (i, base) in [9.0, 18.0, 28.0, 18.0, 9.0].into_iter().enumerate() {
            let live = if self.recorder.is_some() {
                (level * 3.0).min(1.0) * 10.0 * (time * 9.0 + i as f32 * 1.3).sin().abs()
            } else {
                0.0
            };
            let h: f32 = base + live;
            let x = full.left() + 24.0 + i as f32 * 6.0;
            painter.line_segment(
                [pos2(x, full.top() + 36.0 - h / 2.0), pos2(x, full.top() + 36.0 + h / 2.0)],
                Stroke::new(3.0, MINT),
            );
        }
        painter.text(pos2(full.left() + 64.0, full.top() + 36.0), Align2::LEFT_CENTER, "Notula", bold(20.0), TEXT);

        let items = [
            (Page::Record, icon::MIC, "Opname"),
            (Page::Transcript, icon::DOC, "Transcriptie"),
            (Page::Notes, icon::NOTES, "Notulen"),
            (Page::Library, icon::HISTORY, "Bibliotheek"),
            (Page::Settings, icon::SETTINGS, "Instellingen"),
        ];
        let row = |i: usize| {
            Rect::from_min_size(pos2(full.left() + 12.0, full.top() + 76.0 + i as f32 * 40.0), vec2(full.width() - 24.0, 36.0))
        };
        // The selection pill slides to the chosen page.
        let selected = items.iter().position(|i| i.0 == self.page).unwrap_or(0);
        let y = ui.ctx().animate_value_with_time(ui.scope_id().with("pill"), row(selected).top() - full.top(), 0.18);
        let pill = Rect::from_min_size(pos2(row(0).left(), full.top() + y), row(0).size());
        painter.rect_filled(pill, CornerRadius::same(8), RAISED);
        painter.rect_filled(
            Rect::from_min_size(pos2(pill.left(), pill.top() + 8.0), vec2(3.0, 20.0)),
            CornerRadius::same(2),
            MINT,
        );
        for (i, (page, glyph, name)) in items.into_iter().enumerate() {
            let rect = row(i);
            let response = ui.interact(rect, ui.scope_id().with(name), Sense::click());
            let active = self.page == page;
            if response.hovered() && !active {
                painter.rect_filled(rect, CornerRadius::same(8), CARD);
            }
            if response.has_focus() {
                painter.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.5, MINT), StrokeKind::Inside);
            }
            painter.text(pos2(rect.left() + 24.0, rect.center().y), Align2::CENTER_CENTER, glyph, icons(16.0), if active { TEXT } else { MUTED });
            painter.text(pos2(rect.left() + 46.0, rect.center().y), Align2::LEFT_CENTER, name, if active { bold(14.0) } else { font(14.0) }, if active { TEXT } else { MUTED });
            if page == Page::Settings && !self.missing.is_empty() {
                painter.circle_filled(pos2(rect.right() - 16.0, rect.center().y), 4.0, SAND);
            }
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, name));
            if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                self.page = page;
                if page == Page::Library {
                    self.library.refresh();
                }
                if page == Page::Settings {
                    self.refresh_models();
                }
            }
        }
        let foot = pos2(full.left() + 26.0, full.bottom() - 30.0);
        painter.text(foot, Align2::CENTER_CENTER, icon::LOCK, icons(14.0), MUTED);
        painter.text(foot + vec2(18.0, 0.0), Align2::LEFT_CENTER, "Lokale verwerking", font(12.0), MUTED);
    }

    /// The bar that is always there while something runs.
    fn transport(&mut self, ui: &mut Ui) {
        ui.horizontal_centered(|ui| {
            if self.recorder.is_some() {
                let pulse = 0.55 + 0.45 * (ui.input(|i| i.time) * 3.5).sin() as f32;
                let (dot, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 6.0, CORAL.gamma_multiply(pulse));
                ui.label(egui::RichText::new(model::clock(self.started.elapsed().as_secs_f64())).font(mono(20.0)).color(TEXT));
                ui.add_space(8.0);
                ui.label(egui::RichText::new(&self.session.title).font(bold(14.0)).color(TEXT));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::button(ui, icon::STOP, "Stop en verwerk", Kind::Danger, true, 0.0).clicked() {
                        self.stop_recording();
                    }
                });
            } else {
                widgets::progress_bar(ui, self.fraction.filter(|_| self.busy == Some(Busy::Installing)), 160.0);
                ui.add_space(6.0);
                ui.label(egui::RichText::new(&self.status).color(MUTED));
            }
        });
    }

    fn toast_layer(&mut self, ctx: &egui::Context) {
        self.toasts.retain(|t| t.since.elapsed().as_secs_f32() < if t.error { 12.0 } else { 4.5 });
        if self.toasts.is_empty() {
            return;
        }
        let mut dismiss = None;
        egui::Area::new(egui::Id::unique("toasts"))
            .anchor(Align2::RIGHT_BOTTOM, vec2(-24.0, -90.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                for (i, toast) in self.toasts.iter().enumerate() {
                    let color = if toast.error { CORAL } else { MINT };
                    let response = Frame::new()
                        .fill(RAISED)
                        .stroke(Stroke::new(1.0, color.gamma_multiply(0.6)))
                        .corner_radius(CornerRadius::same(12))
                        .inner_margin(Margin::symmetric(16, 12))
                        .show(ui, |ui| {
                            ui.set_width(340.0);
                            ui.horizontal_top(|ui| {
                                let glyph = if toast.error { icon::WARNING } else { icon::CHECK };
                                ui.label(egui::RichText::new(glyph).font(icons(16.0)).color(color));
                                ui.add(egui::Label::new(egui::RichText::new(&toast.text).color(TEXT)).wrap());
                            });
                        })
                        .response;
                    if response.interact(Sense::click()).clicked() {
                        dismiss = Some(i);
                    }
                }
            });
        if let Some(i) = dismiss {
            self.toasts.remove(i);
        }
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
    }

    fn window_edges(ui: &mut Ui) {
        use egui::viewport::ResizeDirection as D;
        if ui.input(|i| i.viewport().maximized.unwrap_or(false)) {
            return;
        }
        let area = ui.ctx().content_rect();
        let Some(p) = ui.input(|i| i.pointer.hover_pos()) else { return };
        let (l, r) = (p.x < area.left() + 5.0, p.x > area.right() - 5.0);
        let (t, b) = (p.y < area.top() + 5.0, p.y > area.bottom() - 5.0);
        let (direction, cursor) = match (l, r, t, b) {
            (true, _, true, _) => (D::NorthWest, egui::CursorIcon::ResizeNorthWest),
            (_, true, true, _) => (D::NorthEast, egui::CursorIcon::ResizeNorthEast),
            (true, _, _, true) => (D::SouthWest, egui::CursorIcon::ResizeSouthWest),
            (_, true, _, true) => (D::SouthEast, egui::CursorIcon::ResizeSouthEast),
            (true, ..) => (D::West, egui::CursorIcon::ResizeWest),
            (_, true, ..) => (D::East, egui::CursorIcon::ResizeEast),
            (_, _, true, _) => (D::North, egui::CursorIcon::ResizeNorth),
            (_, _, _, true) => (D::South, egui::CursorIcon::ResizeSouth),
            _ => return,
        };
        ui.ctx().set_cursor_icon(cursor);
        if ui.input(|i| i.pointer.primary_pressed()) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::BeginResize(direction));
        }
    }
}

fn capture(ctx: &egui::Context, path: PathBuf, close: bool) {
    let window = ctx.clone();
    let save = egui::ScreenshotCallback::new(move |image| {
        let mut out = format!("P6\n{} {}\n255\n", image.width(), image.height()).into_bytes();
        out.extend(image.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b()]));
        let _ = std::fs::write(&path, out);
        if close {
            window.send_viewport_cmd(egui::ViewportCommand::Close);
            window.request_repaint();
        }
    });
    ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(save));
}

/// Title and subtitle at the top of a page, with its actions on the right.
fn page_header(ui: &mut Ui, title: &str, subtitle: &str, actions: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let width = (ui.available_width() - 340.0).max(220.0);
            ui.set_width(width);
            ui.add(egui::Label::new(egui::RichText::new(title).font(bold(28.0)).color(TEXT)).truncate());
            ui.add(egui::Label::new(egui::RichText::new(subtitle).color(MUTED)).truncate());
        });
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), actions);
    });
    ui.add_space(14.0);
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_events();

        if ctx.input(|i| i.viewport().close_requested()) && (self.recorder.is_some() || self.busy == Some(Busy::Transcribing)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.toast("Rond eerst de opname of verwerking af", true);
        }
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::O)) {
            self.pick_files();
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        self.import(dropped);

        if let Some(recorder) = &self.recorder {
            if self.wave_tick.elapsed().as_millis() >= 55 {
                self.wave_tick = Instant::now();
                self.wave.push_back(recorder.levels.take());
                while self.wave.len() > 400 {
                    self.wave.pop_front();
                }
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(30));
        }

        egui::Panel::left("rail")
            .exact_size(212.0)
            .resizable(false)
            .frame(Frame::new().fill(RAIL))
            .show(ui, |ui| self.sidebar(ui));
        egui::Panel::top("title")
            .exact_size(36.0)
            .show_separator_line(false)
            .frame(Frame::new().fill(BG))
            .show(ui, |ui| self.title_bar(ui));
        let own_stop = self.recorder.is_some() && self.page == Page::Record;
        if !own_stop && (self.recorder.is_some() || self.busy.is_some()) {
            egui::Panel::bottom("transport")
                .exact_size(66.0)
                .frame(Frame::new().fill(CARD).inner_margin(Margin::symmetric(28, 8)))
                .show(ui, |ui| self.transport(ui));
        }
        egui::CentralPanel::default()
            .frame(Frame::new().fill(BG).inner_margin(Margin { left: 32, right: 32, top: 4, bottom: 20 }))
            .show(ui, |ui| {
                match self.page {
                    Page::Record => record::show(self, ui),
                    Page::Transcript => transcript::show(self, ui),
                    Page::Notes => notes::show(self, ui),
                    Page::Library => library::show(self, ui),
                    Page::Settings => settings::show(self, ui),
                }
            });

        self.toast_layer(&ctx);
        Self::window_edges(ui);
        self.keep_prefs();
        self.screenshot(&ctx);
    }
}
