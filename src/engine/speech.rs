//! Speech to text through a local whisper.cpp server, which keeps the model in memory.

use super::{agent, setup, threads, Server};
use crate::audio;
use crate::model::Segment;
use std::path::Path;
use std::time::Duration;

/// Peak level below which a stretch counts as silence (about -44 dBFS).
/// Whisper invents sentences for silence, so those are never kept.
const SILENCE: u16 = 200;

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Language {
    #[default]
    Dutch,
    English,
    Auto,
    ToEnglish,
}

impl Language {
    pub const ALL: [(Language, &'static str); 4] = [
        (Language::Dutch, "Nederlands"),
        (Language::English, "Engels"),
        (Language::Auto, "Automatisch"),
        (Language::ToEnglish, "Vertaal naar Engels"),
    ];

    fn code(self) -> &'static str {
        match self {
            Language::Dutch => "nl",
            Language::English => "en",
            Language::Auto | Language::ToEnglish => "auto",
        }
    }
}

#[derive(Default)]
pub struct Speech {
    server: Option<(String, Server)>,
}

impl Speech {
    fn server(&mut self, model: &str) -> Result<u16, String> {
        if let Some((loaded, server)) = &mut self.server {
            if loaded == model && server.alive() {
                return Ok(server.port);
            }
        }
        self.server = None;
        if !setup::installed(setup::Component::SpeechEngine) {
            return Err("Installeer eerst de spraakherkenning bij Instellingen.".into());
        }
        let info = setup::model(model).ok_or("Kies eerst een spraakmodel bij Instellingen.")?;
        let dir = setup::models_dir();
        if !dir.join(info.file).is_file() {
            return Err("Het gekozen spraakmodel is niet geïnstalleerd.".into());
        }
        let threads = threads().to_string();
        let args = ["-m", info.file, "-t", &threads, "--vad", "-vm", setup::VAD_MODEL];
        // A GPU engine that cannot start (old driver) falls back to the CPU engine.
        let mut failure = String::new();
        let server = setup::whisper_servers()
            .iter()
            .find_map(|program| Server::start(program, &dir, &args, "whisper").map_err(|e| failure = e).ok())
            .ok_or(failure)?;
        let port = server.port;
        self.server = Some((model.to_string(), server));
        Ok(port)
    }

    pub fn unload(&mut self) {
        self.server = None;
    }

    /// Transcribes one 16 kHz mono WAV file.
    pub fn transcribe(
        &mut self,
        model: &str,
        language: Language,
        wav: &Path,
        source: &str,
        offset: f64,
    ) -> Result<Vec<Segment>, String> {
        let bytes = std::fs::read(wav).map_err(|e| format!("Audio lezen mislukt: {e}"))?;
        let samples = audio::parse_wav(&bytes).ok_or("Onbekend audioformaat.")?;
        if peak(&samples) < SILENCE {
            return Ok(Vec::new());
        }
        let port = self.server(model)?;

        let boundary = "notula-7f3a9c2e5b1d4860";
        let mut body = Vec::with_capacity(bytes.len() + 1024);
        let mut fields = vec![
            ("response_format", "verbose_json"),
            ("temperature", "0.0"),
            // Without this the server cuts lines at 60 characters, in the middle of sentences.
            ("max_len", "400"),
            ("language", language.code()),
        ];
        if language == Language::ToEnglish {
            fields.push(("translate", "true"));
        }
        for (name, value) in fields {
            body.extend_from_slice(
                format!("--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n").as_bytes(),
            );
        }
        body.extend_from_slice(
            format!("--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"audio.wav\"\r\nContent-Type: audio/wav\r\n\r\n").as_bytes(),
        );
        body.extend_from_slice(&bytes);
        body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());

        let reply: serde_json::Value = agent(Duration::from_secs(3 * 3600))
            .post(format!("http://127.0.0.1:{port}/inference"))
            .header("Content-Type", format!("multipart/form-data; boundary={boundary}"))
            .send(&body[..])
            .map_err(|e| format!("Transcriberen mislukt: {e}"))?
            .body_mut()
            .with_config()
            .limit(512 << 20)
            .read_json()
            .map_err(|e| format!("Onleesbaar antwoord van whisper.cpp: {e}"))?;
        parse(&reply, &samples, source, offset)
    }
}

fn peak(samples: &[i16]) -> u16 {
    samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0)
}

/// Text that is only a sound description, such as `[BLANK_AUDIO]` or `(muziek)`.
fn is_noise_tag(text: &str) -> bool {
    (text.starts_with('[') && text.ends_with(']')) || (text.starts_with('(') && text.ends_with(')'))
}

fn parse(reply: &serde_json::Value, samples: &[i16], source: &str, offset: f64) -> Result<Vec<Segment>, String> {
    let rows = reply["segments"]
        .as_array()
        .ok_or_else(|| reply["error"].as_str().unwrap_or("whisper.cpp gaf geen transcriptie.").to_string())?;
    let at = |seconds: f64| ((seconds.max(0.0) * audio::RATE as f64) as usize).min(samples.len());
    Ok(rows
        .iter()
        .filter_map(|row| {
            let text = row["text"].as_str()?.trim();
            let (start, end) = (row["start"].as_f64()?, row["end"].as_f64()?);
            let logprob = row["avg_logprob"].as_f64().unwrap_or(0.0);
            let no_speech = row["no_speech_prob"].as_f64().unwrap_or(0.0);
            let (a, b) = (at(start), at(end));
            if text.is_empty()
                || is_noise_tag(text)
                || (no_speech > 0.6 && logprob < -0.7)
                || peak(&samples[a..b.max(a)]) < SILENCE
            {
                return None;
            }
            Some(Segment {
                start: start + offset,
                end: end + offset,
                text: text.to_string(),
                source: source.to_string(),
                confidence: Some((1.0 + logprob / 5.0).clamp(0.0, 1.0)),
                ..Default::default()
            })
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drops_silence_and_sound_tags() {
        let mut samples = vec![3000i16; audio::RATE as usize];
        samples.extend(vec![0i16; audio::RATE as usize]);
        let reply = serde_json::json!({"segments": [
            {"text": " Hallo daar", "start": 0.0, "end": 1.0},
            {"text": " [BLANK_AUDIO]", "start": 0.0, "end": 1.0},
            {"text": " Bedankt voor het kijken", "start": 1.0, "end": 2.0}
        ]});
        let rows = parse(&reply, &samples, "mic", 10.0).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].start, rows[0].text.as_str()), (10.0, "Hallo daar"));
    }
}
