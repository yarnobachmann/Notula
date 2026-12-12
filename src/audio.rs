//! Simultaneous microphone and speaker (loopback) capture through WASAPI.
//! Both tracks are stored as 16 kHz mono 16-bit WAV, which is what the engines read.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};
use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};

pub const RATE: u32 = 16_000;
const CHUNK_SECONDS: f64 = 10.0;

#[derive(Clone)]
pub struct Endpoint {
    pub id: String,
    pub name: String,
    pub is_default: bool,
}

pub struct Devices {
    pub inputs: Vec<Endpoint>,
    pub outputs: Vec<Endpoint>,
}

fn endpoints(direction: Direction) -> Result<Vec<Endpoint>, String> {
    let err = |e: wasapi::WasapiError| e.to_string();
    let enumerator = DeviceEnumerator::new().map_err(err)?;
    let default = enumerator.get_default_device(direction).ok().and_then(|d| d.get_id().ok());
    let collection = enumerator.get_device_collection(direction).map_err(err)?;
    let mut list = Vec::new();
    for i in 0..collection.get_nbr_devices().map_err(err)? {
        let Ok(device) = collection.get_device_at_index(i) else { continue };
        let Ok(id) = device.get_id() else { continue };
        let name = device.get_friendlyname().unwrap_or_else(|_| "Audioapparaat".into());
        let is_default = default.as_deref() == Some(id.as_str());
        list.push(Endpoint { id, name, is_default });
    }
    Ok(list)
}

/// Lists devices on a short-lived thread so the UI thread keeps its own COM mode.
pub fn list_devices() -> Result<Devices, String> {
    std::thread::spawn(|| {
        let _ = wasapi::initialize_mta();
        Ok(Devices { inputs: endpoints(Direction::Capture)?, outputs: endpoints(Direction::Render)? })
    })
    .join()
    .map_err(|_| "Audioapparaten lezen is mislukt.".to_string())?
}

/// A 16 kHz mono PCM16 writer that keeps its header valid while it grows.
pub struct WavWriter {
    file: File,
    bytes: u32,
    patched: u32,
}

impl WavWriter {
    pub fn create(path: &Path) -> io::Result<Self> {
        let mut file = File::create(path)?;
        file.write_all(&wav_header(0))?;
        Ok(Self { file, bytes: 0, patched: 0 })
    }

    pub fn write(&mut self, pcm: &[u8]) -> io::Result<()> {
        self.file.write_all(pcm)?;
        self.bytes += pcm.len() as u32;
        // Refresh the header every few seconds, so audio survives a crash.
        if self.bytes - self.patched > RATE * 2 * 3 {
            self.patch()?;
        }
        Ok(())
    }

    fn patch(&mut self) -> io::Result<()> {
        self.patched = self.bytes;
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&wav_header(self.bytes))?;
        self.file.seek(SeekFrom::End(0))?;
        Ok(())
    }

    pub fn frames(&self) -> u64 {
        self.bytes as u64 / 2
    }

    pub fn finish(mut self) -> io::Result<()> {
        self.patch()?;
        self.file.flush()
    }
}

pub fn wav_header(data: u32) -> [u8; 44] {
    let mut h = [0u8; 44];
    h[0..4].copy_from_slice(b"RIFF");
    h[4..8].copy_from_slice(&(36 + data).to_le_bytes());
    h[8..16].copy_from_slice(b"WAVEfmt ");
    h[16..20].copy_from_slice(&16u32.to_le_bytes());
    h[20..22].copy_from_slice(&1u16.to_le_bytes());
    h[22..24].copy_from_slice(&1u16.to_le_bytes());
    h[24..28].copy_from_slice(&RATE.to_le_bytes());
    h[28..32].copy_from_slice(&(RATE * 2).to_le_bytes());
    h[32..34].copy_from_slice(&2u16.to_le_bytes());
    h[34..36].copy_from_slice(&16u16.to_le_bytes());
    h[36..40].copy_from_slice(b"data");
    h[40..44].copy_from_slice(&data.to_le_bytes());
    h
}

/// Reads the samples of a PCM16 mono 16 kHz WAV; `None` for any other layout.
pub fn read_wav(path: &Path) -> Option<Vec<i16>> {
    let bytes = std::fs::read(path).ok()?;
    parse_wav(&bytes)
}

pub fn parse_wav(bytes: &[u8]) -> Option<Vec<i16>> {
    if bytes.get(0..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut at = 12;
    let mut format_ok = false;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().ok()?) as usize;
        let body = &bytes[at + 8..(at + 8).saturating_add(size).min(bytes.len())];
        if id == b"fmt " && body.len() >= 16 {
            format_ok = u16::from_le_bytes([body[0], body[1]]) == 1
                && u16::from_le_bytes([body[2], body[3]]) == 1
                && u32::from_le_bytes(body[4..8].try_into().ok()?) == RATE
                && u16::from_le_bytes([body[14], body[15]]) == 16;
        } else if id == b"data" {
            return format_ok
                .then(|| body.chunks_exact(2).map(|c| i16::from_le_bytes([c[0], c[1]])).collect());
        }
        at = at.saturating_add(8 + size + (size & 1));
    }
    None
}

pub struct Chunk {
    pub path: PathBuf,
    pub source: &'static str,
    pub offset: f64,
}

/// Current peak level per source, readable from the UI thread.
#[derive(Default)]
pub struct Levels {
    mic: AtomicU32,
    meeting: AtomicU32,
}

impl Levels {
    fn slot(&self, source: &str) -> &AtomicU32 {
        if source == "mic" { &self.mic } else { &self.meeting }
    }

    fn raise(&self, source: &str, peak: f32) {
        self.slot(source).fetch_max(peak.to_bits(), Ordering::Relaxed);
    }

    /// Returns the peaks since the previous call.
    pub fn take(&self) -> (f32, f32) {
        (
            f32::from_bits(self.mic.swap(0, Ordering::Relaxed)),
            f32::from_bits(self.meeting.swap(0, Ordering::Relaxed)),
        )
    }
}

pub struct Recorder {
    stop: Arc<AtomicBool>,
    pub levels: Arc<Levels>,
    threads: Vec<JoinHandle<Result<PathBuf, String>>>,
}

impl Recorder {
    /// Starts both streams and returns once audio is flowing, or with the reason it is not.
    pub fn start(
        dir: &Path,
        microphone: &str,
        output: &str,
        on_chunk: impl Fn(Chunk) + Send + Clone + 'static,
    ) -> Result<Self, String> {
        let stop = Arc::new(AtomicBool::new(false));
        let levels = Arc::new(Levels::default());
        let mut recorder = Recorder { stop: stop.clone(), levels: levels.clone(), threads: Vec::new() };
        for (source, id, full) in [("mic", microphone, "microfoon.wav"), ("meeting", output, "pc-audio.wav")] {
            let (ready_tx, ready_rx) = mpsc::channel();
            let task = Task {
                dir: dir.to_path_buf(),
                id: id.to_string(),
                source,
                full: dir.join(full),
                stop: stop.clone(),
                levels: levels.clone(),
            };
            let on_chunk = on_chunk.clone();
            recorder.threads.push(std::thread::spawn(move || task.run(ready_tx, on_chunk)));
            match ready_rx.recv_timeout(Duration::from_secs(10)) {
                Ok(Ok(())) => {}
                Ok(Err(e)) => {
                    let _ = recorder.stop();
                    return Err(format!("Audio starten mislukt ({source}): {e}"));
                }
                Err(_) => {
                    stop.store(true, Ordering::Relaxed);
                    return Err(format!("Windows-audio reageert niet ({source})."));
                }
            }
        }
        Ok(recorder)
    }

    /// Stops both streams and returns the full track per source.
    pub fn stop(&mut self) -> Result<Vec<(PathBuf, &'static str)>, String> {
        self.stop.store(true, Ordering::Relaxed);
        let mut tracks = Vec::new();
        let mut failure = None;
        for (thread, source) in self.threads.drain(..).zip(["mic", "meeting"]) {
            match thread.join() {
                Ok(Ok(path)) => tracks.push((path, source)),
                Ok(Err(e)) => failure = Some(format!("Audio opslaan mislukt ({source}): {e}")),
                Err(_) => failure = Some(format!("Opnamethread gestopt ({source}).")),
            }
        }
        match failure {
            Some(e) => Err(e),
            None => Ok(tracks),
        }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

struct Task {
    dir: PathBuf,
    id: String,
    source: &'static str,
    full: PathBuf,
    stop: Arc<AtomicBool>,
    levels: Arc<Levels>,
}

impl Task {
    fn run(
        self,
        ready: mpsc::Sender<Result<(), String>>,
        on_chunk: impl Fn(Chunk),
    ) -> Result<PathBuf, String> {
        let report = ready.clone();
        let result = self.capture(ready, on_chunk);
        if let Err(e) = &result {
            let _ = report.send(Err(e.clone()));
        }
        result
    }

    fn capture(
        &self,
        ready: mpsc::Sender<Result<(), String>>,
        on_chunk: impl Fn(Chunk),
    ) -> Result<PathBuf, String> {
        fn err(e: impl std::fmt::Display) -> String {
            e.to_string()
        }
        let _ = wasapi::initialize_mta();
        let enumerator = DeviceEnumerator::new().map_err(err)?;
        let device = enumerator.get_device(&self.id).map_err(err)?;
        let mut client = device.get_iaudioclient().map_err(err)?;
        let format = WaveFormat::new(16, 16, SampleType::Int, RATE as usize, 1, None);
        // Capturing from a render device switches WASAPI into loopback mode.
        let mode = StreamMode::PollingShared { autoconvert: true, buffer_duration_hns: 10_000_000 };
        client.initialize_client(&format, Direction::Capture, mode, None).map_err(err)?;
        let capture = client.get_audiocaptureclient().map_err(err)?;

        let mut full = WavWriter::create(&self.full).map_err(err)?;
        let chunk_path = |i: u32| self.dir.join(format!("{}-{i:04}.wav", self.source));
        let mut index = 0;
        let mut chunk = WavWriter::create(&chunk_path(index)).map_err(err)?;
        let mut offset = 0.0;
        let mut queue = VecDeque::new();

        client.start_stream().map_err(err)?;
        let started = Instant::now();
        let _ = ready.send(Ok(()));

        loop {
            let stopping = self.stop.load(Ordering::Relaxed);
            std::thread::sleep(Duration::from_millis(10));
            while capture.get_next_packet_size().map_err(err)?.unwrap_or(0) > 0 {
                capture.read_from_device_to_deque(&mut queue).map_err(err)?;
            }
            let mut pcm: Vec<u8> = queue.drain(..).collect();
            // Loopback delivers nothing while the PC is silent. Fill those gaps with silence,
            // so both tracks share one clock and timestamps stay correct.
            let expected = (started.elapsed().as_secs_f64() * RATE as f64) as u64;
            let have = full.frames() + pcm.len() as u64 / 2;
            if expected > have + RATE as u64 / 2 {
                pcm.resize(pcm.len() + ((expected - have - RATE as u64 / 10) * 2) as usize, 0);
            }
            let peak = pcm
                .chunks_exact(2)
                .map(|c| i16::from_le_bytes([c[0], c[1]]).unsigned_abs())
                .max()
                .unwrap_or(0);
            self.levels.raise(self.source, peak as f32 / 32768.0);
            full.write(&pcm).map_err(err)?;
            chunk.write(&pcm).map_err(err)?;

            let seconds = chunk.frames() as f64 / RATE as f64;
            if seconds >= CHUNK_SECONDS || (stopping && seconds > 0.0) {
                chunk.finish().map_err(err)?;
                on_chunk(Chunk { path: chunk_path(index), source: self.source, offset });
                offset += seconds;
                index += 1;
                if stopping {
                    break;
                }
                chunk = WavWriter::create(&chunk_path(index)).map_err(err)?;
            } else if stopping {
                drop(chunk);
                let _ = std::fs::remove_file(chunk_path(index));
                break;
            }
        }
        client.stop_stream().map_err(err)?;
        full.finish().map_err(err)?;
        Ok(self.full.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_round_trip() {
        let mut bytes = wav_header(4).to_vec();
        bytes.extend_from_slice(&[1, 0, 0xff, 0xff]);
        assert_eq!(parse_wav(&bytes), Some(vec![1, -1]));
        assert_eq!(parse_wav(b"nonsense"), None);
    }
}
