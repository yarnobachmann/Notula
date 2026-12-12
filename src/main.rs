//! Notula: local meeting recording, transcription and minutes.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod audio;
mod engine;
mod model;
mod ui;

use eframe::egui;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(flag) = args.first() {
        // A windowed program has no console of its own; borrow the caller's for the checks.
        // SAFETY: attaching to the parent console takes no pointers.
        unsafe {
            windows_sys::Win32::System::Console::AttachConsole(windows_sys::Win32::System::Console::ATTACH_PARENT_PROCESS);
        }
        std::process::exit(check(flag, args.get(1)));
    }
    if let Err(e) = run() {
        rfd::MessageDialog::new()
            .set_title("Notula")
            .set_description(format!("Notula kan niet starten: {e}"))
            .show();
        std::process::exit(1);
    }
}

fn run() -> eframe::Result {
    let viewport = egui::ViewportBuilder::default()
        .with_title("Notula")
        .with_inner_size([1180.0, 800.0])
        .with_min_inner_size([940.0, 640.0])
        .with_decorations(false)
        .with_drag_and_drop(true)
        .with_icon(icon());
    let options = eframe::NativeOptions { viewport, centered: true, ..Default::default() };
    eframe::run_native("Notula", options, Box::new(|cc| Ok(Box::new(ui::App::new(cc)))))
}

/// The window icon: the five-bar Notula mark, drawn so no image file is needed at run time.
fn icon() -> egui::IconData {
    const N: usize = 64;
    let mut rgba = vec![0u8; N * N * 4];
    for y in 0..N {
        for x in 0..N {
            let bar = [(12usize, 14usize), (22, 28), (32, 44), (42, 28), (52, 14)]
                .iter()
                .any(|&(cx, h)| x.abs_diff(cx) <= 3 && y.abs_diff(N / 2) <= h / 2);
            let pixel = if bar { [0x97, 0xdd, 0xc4, 255] } else { [0x17, 0x16, 0x15, 255] };
            rgba[(y * N + x) * 4..][..4].copy_from_slice(&pixel);
        }
    }
    egui::IconData { rgba, width: N as u32, height: N as u32 }
}

/// Command line checks: `--self-test`, `--startup-check`, `--audio-check`, `--capture-check N`,
/// `--install` (everything that is missing) and `--transcribe <file>`.
fn check(flag: &str, value: Option<&String>) -> i32 {
    let result = match flag {
        "--self-test" => self_test(),
        "--startup-check" => startup_check(),
        "--audio-check" => audio_check(),
        "--capture-check" => capture_check(value.and_then(|v| v.parse().ok()).unwrap_or(3)),
        "--install" => install(),
        "--transcribe" => transcribe(value),
        other => Err(format!("Onbekende optie: {other}")),
    };
    match result {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

fn self_test() -> Result<(), String> {
    let rows = model::merge_timeline(vec![model::Segment {
        start: 0.0,
        end: 1.0,
        text: "ok".into(),
        source: "mic".into(),
        ..Default::default()
    }]);
    let session = model::SessionFile { transcript: rows, ..Default::default() };
    model::export("json", &session)?;
    println!("Gegevensmodel en export: OK");
    Ok(())
}

fn startup_check() -> Result<(), String> {
    let devices = audio::list_devices()?;
    println!("{} microfoon(s), {} uitvoerapparaat(en)", devices.inputs.len(), devices.outputs.len());
    use engine::setup::Component as C;
    let mut all = vec![C::VcRuntime, C::SpeechEngine, C::Ffmpeg, C::Speakers, C::Notes];
    all.extend(engine::setup::MODELS.iter().map(|m| C::Model(m.key)));
    for component in all {
        let state = if engine::setup::installed(component) { "aanwezig" } else { "ontbreekt" };
        println!("{}: {state}", engine::setup::label(component));
    }
    Ok(())
}

fn audio_check() -> Result<(), String> {
    let devices = audio::list_devices()?;
    for (kind, list) in [("Microfoon", devices.inputs), ("Uitvoer", devices.outputs)] {
        for d in list {
            println!("{kind} | {}{} | {}", d.name, if d.is_default { " [standaard]" } else { "" }, d.id);
        }
    }
    Ok(())
}

fn capture_check(seconds: u64) -> Result<(), String> {
    let devices = audio::list_devices()?;
    let pick = |list: &[audio::Endpoint]| {
        list.iter().find(|d| d.is_default).or(list.first()).map(|d| d.id.clone()).ok_or("Geen audioapparaat")
    };
    let dir = std::env::temp_dir().join(format!("notula-capture-check-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let result = (|| {
        let mut recorder = audio::Recorder::start(&dir, &pick(&devices.inputs)?, &pick(&devices.outputs)?, |_| {})?;
        std::thread::sleep(std::time::Duration::from_secs(seconds.clamp(1, 30)));
        let tracks = recorder.stop()?;
        if tracks.len() != 2 {
            return Err("Niet beide audiobronnen zijn vastgelegd.".to_string());
        }
        for (path, _) in tracks {
            let samples = audio::read_wav(&path).ok_or("Ongeldige WAV")?;
            let peak = samples.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0);
            println!(
                "{} · {:.2} s · piek {peak} · WAV OK",
                path.file_name().unwrap_or_default().to_string_lossy(),
                samples.len() as f64 / audio::RATE as f64
            );
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&dir);
    result
}

fn install() -> Result<(), String> {
    for component in engine::setup::recommended() {
        engine::setup::install(component, &|text, fraction| {
            if fraction.is_none() {
                println!("{text}");
            }
        })?;
        println!("{}: OK", engine::setup::label(component));
    }
    Ok(())
}

/// Runs the same pipeline as the window on one file and prints the result.
fn transcribe(path: Option<&String>) -> Result<(), String> {
    use engine::pipeline::{Event, Job, Options, Pipeline};
    use engine::setup::{installed, installed_models, Component};
    let path = path.ok_or("Geef een bestand op.")?;
    let model = installed_models().first().ok_or("Geen spraakmodel geïnstalleerd.")?.key;
    let pipeline = Pipeline::new(|| {});
    pipeline.send(Job::Files {
        options: Options {
            model: model.into(),
            language: engine::speech::Language::Auto,
            diarize: installed(Component::Speakers),
        },
        paths: vec![path.into()],
    });
    loop {
        match pipeline.events.recv().map_err(|e| e.to_string())? {
            Event::Transcript { segments, .. } => {
                println!("{}", model::transcript_text(&segments));
                if !installed(Component::Notes) {
                    return Ok(());
                }
                pipeline.send(Job::Notes { segments });
            }
            Event::Notes(minutes) => {
                println!("{}", minutes.to_markdown("Test"));
                return Ok(());
            }
            Event::Failed(e) => return Err(e),
            Event::Warning(e) => eprintln!("{e}"),
            _ => {}
        }
    }
}
