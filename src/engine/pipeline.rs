//! One background thread that runs all engine work in order and reports back to the UI.

use super::{command, notes, setup, speakers, speech::{Language, Speech}};
use crate::audio;
use crate::model::{self, Minutes, Segment};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

#[derive(Clone)]
pub struct Options {
    pub model: String,
    pub language: Language,
    pub diarize: bool,
}

pub enum Job {
    /// A live batch while recording; skipped once the recording has been stopped.
    Chunk { epoch: u64, options: Options, path: PathBuf, source: &'static str, offset: f64 },
    Finalize { options: Options, tracks: Vec<(PathBuf, &'static str)> },
    Files { options: Options, paths: Vec<PathBuf> },
    Notes { segments: Vec<Segment> },
    Install(Vec<setup::Component>),
}

pub enum Event {
    Live(Vec<Segment>),
    Progress(String, Option<f32>),
    Warning(String),
    Transcript { segments: Vec<Segment>, media: BTreeMap<String, String> },
    Notes(Minutes),
    Installed,
    Failed(String),
}

pub struct Pipeline {
    jobs: Sender<Job>,
    pub events: Receiver<Event>,
    epoch: Arc<AtomicU64>,
}

impl Pipeline {
    pub fn new(wake: impl Fn() + Send + 'static) -> Self {
        let (jobs, inbox) = channel::<Job>();
        let (outbox, events) = channel::<Event>();
        let epoch = Arc::new(AtomicU64::new(0));
        let current = epoch.clone();
        std::thread::spawn(move || {
            let emit = move |event| {
                let _ = outbox.send(event);
                wake();
            };
            let mut speech = Speech::default();
            for job in inbox {
                if let Err(message) = run(job, &mut speech, &current, &emit) {
                    emit(Event::Failed(message));
                }
            }
        });
        Pipeline { jobs, events, epoch }
    }

    pub fn send(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    /// A callback for the recorder that queues each finished batch for live text.
    pub fn live_sender(&self, options: Options) -> impl Fn(audio::Chunk) + Send + Clone + 'static {
        let jobs = self.jobs.clone();
        let epoch = self.epoch.load(Ordering::SeqCst);
        move |chunk: audio::Chunk| {
            let _ = jobs.send(Job::Chunk {
                epoch,
                options: options.clone(),
                path: chunk.path,
                source: chunk.source,
                offset: chunk.offset,
            });
        }
    }

    /// Makes queued live batches obsolete.
    pub fn end_live(&self) {
        self.epoch.fetch_add(1, Ordering::SeqCst);
    }
}

fn run(job: Job, speech: &mut Speech, epoch: &AtomicU64, emit: &dyn Fn(Event)) -> Result<(), String> {
    let say = |text: String| emit(Event::Progress(text, None));
    match job {
        Job::Chunk { epoch: of, options, path, source, offset } => {
            if of == epoch.load(Ordering::SeqCst) {
                // A failed live batch is only a warning: the final pass reads the full track again.
                match speech.transcribe(&options.model, options.language, &path, source, offset) {
                    Ok(rows) => emit(Event::Live(rows)),
                    Err(e) => emit(Event::Warning(format!("Live transcriptie: {e}"))),
                }
            }
        }
        Job::Finalize { options, tracks } => {
            let mut rows = Vec::new();
            for (path, source) in tracks {
                say(format!("Eindtranscriptie · {}", if source == "mic" { "microfoon" } else { "pc-geluid" }));
                let mut found = speech.transcribe(&options.model, options.language, &path, source, 0.0)?;
                if options.diarize && source != "mic" {
                    label(&path, &mut found, emit);
                }
                rows.extend(found);
            }
            emit(Event::Transcript { segments: model::merge_timeline(rows), media: BTreeMap::new() });
        }
        Job::Files { options, paths } => {
            let mut rows: Vec<Segment> = Vec::new();
            let mut media = BTreeMap::new();
            for (i, path) in paths.iter().enumerate() {
                let mut name = path.file_name().and_then(|n| n.to_str()).unwrap_or("bestand").to_string();
                if media.contains_key(&name) {
                    name = format!("{name} ({})", i + 1);
                }
                media.insert(name.clone(), path.display().to_string());
                say(format!("Bestand {} van {} · {name}", i + 1, paths.len()));
                let (wav, temporary) = as_wav(path)?;
                let result = speech.transcribe(&options.model, options.language, &wav, &name, 0.0);
                let result = result.map(|mut found| {
                    if options.diarize {
                        label(&wav, &mut found, emit);
                    }
                    found
                });
                if temporary {
                    let _ = std::fs::remove_file(&wav);
                }
                let found = result?;
                emit(Event::Live(found.clone()));
                rows.extend(found);
            }
            emit(Event::Transcript { segments: rows, media });
        }
        Job::Notes { segments } => {
            emit(Event::Notes(notes::summarize(&segments, &say)?));
        }
        Job::Install(components) => {
            speech.unload();
            for component in components {
                setup::install(component, &|text, fraction| {
                    emit(Event::Progress(text.to_string(), fraction))
                })?;
                emit(Event::Installed);
            }
            emit(Event::Progress("Installatie voltooid".into(), Some(1.0)));
        }
    }
    Ok(())
}

fn label(wav: &Path, rows: &mut [Segment], emit: &dyn Fn(Event)) {
    if rows.is_empty() {
        return;
    }
    emit(Event::Progress("Stemmen vergelijken…".into(), None));
    match speakers::diarize(wav) {
        Ok(turns) => model::label_speakers(rows, &turns, 0.0),
        Err(e) => emit(Event::Warning(format!("Sprekers konden niet worden verdeeld: {e}"))),
    }
}

/// Returns a 16 kHz mono WAV for any audio or video file, converting with FFmpeg when needed.
fn as_wav(path: &Path) -> Result<(PathBuf, bool), String> {
    if audio::read_wav(path).is_some() {
        return Ok((path.to_path_buf(), false));
    }
    let ffmpeg = setup::ffmpeg().ok_or("Installeer FFmpeg bij Instellingen om dit bestand te openen.")?;
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let out = std::env::temp_dir().join(format!(
        "notula-{}-{}.wav",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    ));
    let result = command(ffmpeg)
        .args(["-nostdin", "-v", "error", "-y", "-i"])
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar", "16000", "-c:a", "pcm_s16le", "-f", "wav"])
        .arg(&out)
        .output()
        .map_err(|e| format!("FFmpeg start niet: {e}"))?;
    if !result.status.success() {
        let _ = std::fs::remove_file(&out);
        let text = String::from_utf8_lossy(&result.stderr);
        return Err(format!("Dit bestand kan niet worden gelezen: {}", text.lines().last().unwrap_or("onbekende fout")));
    }
    Ok((out, true))
}

pub const PREVIEW: (usize, usize) = (640, 360);

/// One RGBA video frame at `seconds`, letterboxed to `PREVIEW`.
pub fn video_frame(path: &Path, seconds: f64) -> Option<Vec<u8>> {
    let (w, h) = PREVIEW;
    let filter = format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2");
    let output = command(setup::ffmpeg()?)
        .args(["-nostdin", "-v", "error", "-ss", &format!("{seconds:.2}"), "-i"])
        .arg(path)
        .args(["-frames:v", "1", "-vf", &filter, "-f", "rawvideo", "-pix_fmt", "rgba", "-"])
        .output()
        .ok()?;
    (output.stdout.len() == w * h * 4).then_some(output.stdout)
}

/// The audio of one transcript line as a WAV in memory, for playback.
pub fn clip(path: &Path, start: f64, end: f64) -> Option<Vec<u8>> {
    let samples = match audio::read_wav(path) {
        Some(all) => {
            let at = |s: f64| ((s.max(0.0) * audio::RATE as f64) as usize).min(all.len());
            all[at(start)..at(end).max(at(start))].to_vec()
        }
        None => {
            let output = command(setup::ffmpeg()?)
                .args(["-nostdin", "-v", "error", "-ss", &format!("{start:.2}"), "-t", &format!("{:.2}", (end - start).max(0.2)), "-i"])
                .arg(path)
                .args(["-vn", "-ac", "1", "-ar", "16000", "-f", "s16le", "-"])
                .output()
                .ok()?;
            output.stdout.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect()
        }
    };
    if samples.is_empty() {
        return None;
    }
    let mut wav = audio::wav_header(samples.len() as u32 * 2).to_vec();
    wav.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    Some(wav)
}
