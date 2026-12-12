//! Transcript and minutes data, merging, speaker labelling and exports.
//! The JSON field names match earlier Notula versions, so old sessions still open.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
pub struct Segment {
    pub start: f64,
    pub end: f64,
    pub text: String,
    pub source: String,
    #[serde(default)]
    pub speaker: Option<String>,
    #[serde(default)]
    pub confidence: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker_name: Option<String>,
}

impl Segment {
    pub fn source_label(&self) -> String {
        match self.source.as_str() {
            "mic" => "Jij (microfoon)".into(),
            "meeting" => "Vergadering (pc-geluid)".into(),
            "mic+meeting" => "Jij + vergadering".into(),
            other => other.into(),
        }
    }

    /// Who spoke: a confirmed name wins over the voice group, which wins over the source.
    pub fn label(&self) -> String {
        match self.speaker_name.as_ref().or(self.speaker.as_ref()) {
            Some(who) if self.source == "meeting" => who.clone(),
            Some(who) => format!("{} · {who}", self.source_label()),
            None => self.source_label(),
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct NoteItem {
    pub text: String,
    #[serde(default)]
    pub source_start: Option<f64>,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub deadline: Option<String>,
    #[serde(default)]
    pub evidence: Option<String>,
    #[serde(default)]
    pub source: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Minutes {
    pub summary: String,
    #[serde(default)]
    pub decisions: Vec<NoteItem>,
    #[serde(default)]
    pub action_items: Vec<NoteItem>,
    #[serde(default)]
    pub uncertainties: Vec<String>,
    #[serde(default)]
    pub points: Vec<NoteItem>,
}

impl Minutes {
    pub fn to_markdown(&self, title: &str) -> String {
        fn items(out: &mut String, rows: &[NoteItem]) {
            if rows.is_empty() {
                out.push_str("Geen punten vastgelegd.\n");
            }
            for item in rows {
                out.push_str("- ");
                out.push_str(&item.text);
                for extra in [&item.owner, &item.deadline].into_iter().flatten() {
                    out.push_str(" · ");
                    out.push_str(extra);
                }
                out.push('\n');
                if let Some(evidence) = &item.evidence {
                    out.push_str(&format!(
                        "  > [{} · {:.1} s] {evidence}\n",
                        item.source.as_deref().unwrap_or(""),
                        item.source_start.unwrap_or(0.0)
                    ));
                }
            }
        }
        let mut out = format!("# {title}\n\n{}\n\n## Besproken\n\n", self.summary);
        items(&mut out, &self.points);
        out.push_str("\n## Besluiten\n\n");
        items(&mut out, &self.decisions);
        out.push_str("\n## Actiepunten\n\n");
        items(&mut out, &self.action_items);
        for note in &self.uncertainties {
            out.push_str(&format!("\n{note}\n"));
        }
        out
    }
}

/// The file that describes one session on disk (`resultaat.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct SessionFile {
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub minutes: Option<Minutes>,
    #[serde(default)]
    pub notes_markdown: String,
    #[serde(default)]
    pub transcript: Vec<Segment>,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub media: std::collections::BTreeMap<String, String>,
}

pub fn normalized(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Orders both tracks on time and folds an echo (same words on both sources) into one line.
pub fn merge_timeline(mut segments: Vec<Segment>) -> Vec<Segment> {
    segments.retain(|s| !s.text.trim().is_empty());
    segments.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.end.total_cmp(&b.end)));
    let mut result: Vec<Segment> = Vec::new();
    for segment in segments {
        let text = normalized(&segment.text);
        let echo = result.iter_mut().find(|old| {
            old.source != segment.source
                && (old.start - segment.start).abs() <= 1.5
                && (old.end - segment.end).abs() <= 2.0
                && normalized(&old.text) == text
        });
        match echo {
            Some(old) => {
                if !old.source.split('+').any(|s| s == segment.source) {
                    old.source = format!("{}+{}", old.source, segment.source);
                }
                if old.speaker.is_none() {
                    old.speaker = segment.speaker;
                }
            }
            None => result.push(segment),
        }
    }
    result
}

/// One voice turn from the diarizer, in seconds relative to its audio file.
pub struct Turn {
    pub start: f64,
    pub end: f64,
    pub speaker: u32,
}

/// Gives a line a speaker only when one voice clearly dominates it.
pub fn label_speakers(segments: &mut [Segment], turns: &[Turn], offset: f64) {
    let mut ordered: Vec<&Turn> = turns.iter().collect();
    ordered.sort_by(|a, b| a.start.total_cmp(&b.start));
    let mut names: Vec<u32> = Vec::new();
    for turn in ordered {
        if !names.contains(&turn.speaker) {
            names.push(turn.speaker);
        }
    }
    for segment in segments {
        let mut overlap = vec![0.0f64; names.len()];
        for turn in turns {
            let seconds = segment.end.min(turn.end + offset) - segment.start.max(turn.start + offset);
            if seconds > 0.0 {
                if let Some(i) = names.iter().position(|n| *n == turn.speaker) {
                    overlap[i] += seconds;
                }
            }
        }
        let Some(best) = (0..overlap.len()).max_by(|a, b| overlap[*a].total_cmp(&overlap[*b])) else {
            continue;
        };
        let winner = overlap[best];
        let runner_up = overlap
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != best)
            .fold(0.0f64, |m, (_, v)| m.max(*v));
        if winner > 0.0 && winner >= 0.55 * (segment.end - segment.start) && winner > 1.5 * runner_up {
            segment.speaker = Some(format!("Spreker {}", best + 1));
        }
    }
}

pub fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0) as u64;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

fn subtitle_time(seconds: f64, separator: char) -> String {
    let ms = (seconds * 1000.0).round().max(0.0) as u64;
    format!(
        "{:02}:{:02}:{:02}{separator}{:03}",
        ms / 3_600_000,
        ms / 60_000 % 60,
        ms / 1000 % 60,
        ms % 1000
    )
}

pub fn transcript_text(segments: &[Segment]) -> String {
    segments
        .iter()
        .map(|s| format!("{}  {}\n{}\n", clock(s.start), s.label(), s.text))
        .collect::<Vec<_>>()
        .join("\n")
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Renders a session in the format that belongs to the file extension.
pub fn export(extension: &str, session: &SessionFile) -> Result<String, String> {
    let segments = &session.transcript;
    let notes = &session.notes_markdown;
    Ok(match extension {
        "srt" | "vtt" => {
            let vtt = extension == "vtt";
            let mut out = String::new();
            if vtt {
                out.push_str("WEBVTT\n\n");
            }
            for (i, s) in segments.iter().enumerate() {
                if !vtt {
                    out.push_str(&format!("{}\n", i + 1));
                }
                let sep = if vtt { '.' } else { ',' };
                out.push_str(&format!(
                    "{} --> {}\n{}: {}\n\n",
                    subtitle_time(s.start, sep),
                    subtitle_time(s.end, sep),
                    s.label(),
                    s.text
                ));
            }
            out
        }
        "json" => serde_json::to_string_pretty(session).map_err(|e| e.to_string())?,
        "html" => format!(
            "<!doctype html>\n<html lang=\"nl\"><meta charset=\"utf-8\"><title>{t}</title>\n\
             <style>body{{font:16px/1.6 Segoe UI,sans-serif;max-width:46rem;margin:3rem auto;padding:0 1rem}}pre{{white-space:pre-wrap;font:inherit}}</style>\n\
             <body><h1>{t}</h1><h2>Notulen</h2><pre>{}</pre><h2>Transcriptie</h2><pre>{}</pre></body></html>\n",
            escape_html(notes),
            escape_html(&transcript_text(segments)),
            t = escape_html(&session.title)
        ),
        "txt" => format!("{notes}\n\nTRANSCRIPTIE\n\n{}", transcript_text(segments)),
        _ => format!("{notes}\n\n## Transcriptie\n\n{}", transcript_text(segments)),
    })
}

pub fn safe_file_part(value: &str) -> String {
    let cleaned: String = value
        .chars()
        .map(|c| if c.is_control() || "<>:\"/\\|?*".contains(c) { '_' } else { c })
        .take(60)
        .collect();
    let cleaned = cleaned.trim().trim_end_matches('.').trim();
    if cleaned.is_empty() {
        "vergadering".into()
    } else {
        cleaned.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(start: f64, end: f64, text: &str, source: &str) -> Segment {
        Segment { start, end, text: text.into(), source: source.into(), ..Default::default() }
    }

    #[test]
    fn merge_orders_by_time_and_keeps_distinct_overlap() {
        let merged = merge_timeline(vec![seg(2.0, 3.0, "Hallo", "mic"), seg(1.0, 4.0, "Andere zin", "meeting")]);
        assert_eq!(merged.iter().map(|s| s.start).collect::<Vec<_>>(), vec![1.0, 2.0]);
    }

    #[test]
    fn merge_collapses_matching_echo() {
        let merged = merge_timeline(vec![
            seg(1.0, 2.0, "Goedemorgen allemaal", "mic"),
            seg(1.2, 2.1, "goedemorgen  allemaal", "meeting"),
        ]);
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].source, "mic+meeting");
    }

    #[test]
    fn labels_repeated_speaker_and_leaves_mixed_line_unassigned() {
        let turns: Vec<Turn> = [(4, 0.0, 3.0), (2, 3.0, 5.0), (4, 5.0, 7.0)]
            .iter()
            .map(|&(speaker, start, end)| Turn { speaker, start, end })
            .collect();
        let mut rows: Vec<Segment> = [(1.0, 2.0), (3.0, 4.0), (5.0, 6.0), (2.0, 4.0)]
            .iter()
            .map(|&(a, b)| seg(a, b, "spraak", "meeting"))
            .collect();
        label_speakers(&mut rows, &turns, 0.0);
        let got: Vec<Option<&str>> = rows.iter().map(|r| r.speaker.as_deref()).collect();
        assert_eq!(got, vec![Some("Spreker 1"), Some("Spreker 2"), Some("Spreker 1"), None]);
    }

    #[test]
    fn exports_use_the_right_timestamps_and_escape_html() {
        let session = SessionFile {
            title: "A < B".into(),
            transcript: vec![seg(1.25, 62.5, "Start", "meeting")],
            ..Default::default()
        };
        assert!(export("srt", &session).unwrap().contains("00:00:01,250 --> 00:01:02,500"));
        assert!(export("vtt", &session).unwrap().contains("00:00:01.250 --> 00:01:02.500"));
        assert!(export("html", &session).unwrap().contains("A &lt; B"));
        assert!(export("md", &session).unwrap().contains("Vergadering (pc-geluid)"));
    }

    #[test]
    fn confirmed_name_replaces_the_voice_group() {
        let mut s = seg(0.0, 1.0, "x", "meeting");
        s.speaker = Some("Spreker 1".into());
        s.speaker_name = Some("Anna".into());
        assert_eq!(s.label(), "Anna");
    }

    #[test]
    fn opens_json_written_by_the_previous_version() {
        let old = r#"{"title":"t","minutes":null,"notes_markdown":"","transcript":[{"start":1,"end":2,"text":"a","source":"mic","speaker":null,"confidence":0.9}]}"#;
        assert_eq!(serde_json::from_str::<SessionFile>(old).unwrap().transcript.len(), 1);
    }
}
