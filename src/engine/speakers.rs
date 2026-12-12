//! Groups voices with sherpa-onnx (Pyannote segmentation and TitaNet embeddings).

use super::{command, setup, threads};
use crate::model::Turn;
use std::path::Path;

pub fn diarize(wav: &Path) -> Result<Vec<Turn>, String> {
    let dir = setup::speakers_dir();
    // Work on a copy next to the models, so the engine only ever sees plain file names.
    let input = dir.join(format!("input-{}.wav", std::process::id()));
    std::fs::copy(wav, &input).map_err(|e| e.to_string())?;
    let threads = threads().to_string();
    let output = command(setup::diarizer())
        .current_dir(&dir)
        .args([
            "--segmentation.pyannote-model=segmentation.onnx",
            &format!("--embedding.model={}", setup::EMBEDDING),
            "--clustering.cluster-threshold=0.5",
            "--min-duration-on=0.3",
            "--min-duration-off=0.5",
            &format!("--segmentation.num-threads={threads}"),
            &format!("--embedding.num-threads={threads}"),
        ])
        .arg(input.file_name().unwrap_or_default())
        .output();
    let _ = std::fs::remove_file(&input);
    let output = output.map_err(|e| format!("sherpa-onnx start niet: {e}"))?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr);
        return Err(text.lines().last().unwrap_or("sherpa-onnx is gestopt").to_string());
    }
    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
    text.push_str(&String::from_utf8_lossy(&output.stderr));
    Ok(parse(&text))
}

/// Reads lines such as `0.115 -- 1.297 speaker_00`.
fn parse(text: &str) -> Vec<Turn> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_whitespace();
            let start = parts.next()?.parse().ok()?;
            (parts.next()? == "--").then_some(())?;
            let end = parts.next()?.parse().ok()?;
            let speaker = parts.next()?.strip_prefix("speaker_")?.parse().ok()?;
            Some(Turn { start, end, speaker })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_turn_lines_and_ignores_the_rest() {
        let turns = super::parse("Started\n0.115 -- 1.297 speaker_00\nprogress 50%\n5.768 -- 6.697 speaker_01\nDuration : 16.790 s\n");
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[1].speaker, 1);
    }
}
