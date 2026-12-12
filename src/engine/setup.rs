//! Detects what is missing on this PC and installs it: engines, models and runtimes.
//! Every download has a fixed address and, where the publisher gives one, a checksum.

use super::{command, find_on_path, root};
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

const WHISPER_RELEASE: &str = "https://github.com/ggml-org/whisper.cpp/releases/download/b5907/";
const WHISPER_MODELS: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/";
/// Voice detection: without it whisper invents sentences for noise.
pub const VAD_MODEL: &str = "ggml-silero-v6.2.0.bin";
const SHERPA: &str = "https://github.com/k2-fsa/sherpa-onnx/releases/download/";
const SHERPA_DIR: &str = "sherpa-onnx-v2.0.4-win-x64-shared-MT-Release-no-tts";
const QWEN: &str = "Qwen3-4B-Instruct-2507-Q4_K_M.gguf";
pub const EMBEDDING: &str = "nemo_en_titanet_small.onnx";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Component {
    VcRuntime,
    SpeechEngine,
    SpeechEngineGpu,
    Model(&'static str),
    Ffmpeg,
    Speakers,
    Notes,
}

pub struct ModelInfo {
    pub key: &'static str,
    pub name: &'static str,
    pub file: &'static str,
    pub size_mb: u32,
    pub hint: &'static str,
    sha256: &'static str,
}

pub const MODELS: [ModelInfo; 4] = [
    ModelInfo { key: "tiny", name: "Tiny", file: "ggml-tiny.bin", size_mb: 78, hint: "Snelst, voor oude pc's", sha256: "be07e048e1e599ad46341c8d2a135645097a538221678b7acdd1b1919c6e1b21" },
    ModelInfo { key: "small", name: "Small", file: "ggml-small.bin", size_mb: 488, hint: "Goede eerste keuze", sha256: "1be3a9b2063867b937e64e2ec7483364a79917e157fa98c5d94b5c1fffea987b" },
    ModelInfo { key: "turbo", name: "Large v3 Turbo", file: "ggml-large-v3-turbo-q5_0.bin", size_mb: 574, hint: "Nauwkeurig, vraagt een snelle pc", sha256: "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2" },
    ModelInfo { key: "large", name: "Large v3", file: "ggml-large-v3.bin", size_mb: 3095, hint: "Meest nauwkeurig, traag zonder GPU", sha256: "64d182b440b98d5203c4f9bd541544d84c605196c4f7b845dfa11fb23594d1e2" },
];

pub fn model(key: &str) -> Option<&'static ModelInfo> {
    MODELS.iter().find(|m| m.key == key)
}

pub fn models_dir() -> PathBuf {
    root().join("whisper")
}

pub fn installed_models() -> Vec<&'static ModelInfo> {
    MODELS.iter().filter(|m| models_dir().join(m.file).is_file()).collect()
}

fn engine_dir(gpu: bool) -> PathBuf {
    root().join(if gpu { "whisper-gpu" } else { "whisper-cpu" })
}

/// The installed engines, the GPU one first.
pub fn whisper_servers() -> Vec<PathBuf> {
    [true, false]
        .into_iter()
        .map(|gpu| engine_dir(gpu).join("whisper-server.exe"))
        .filter(|p| p.is_file())
        .collect()
}

pub fn diarizer() -> PathBuf {
    root().join("sherpa").join("sherpa-onnx-offline-speaker-diarization.exe")
}

pub fn speakers_dir() -> PathBuf {
    root().join("speakers")
}

pub fn llama_server() -> Option<PathBuf> {
    let managed = root().join("notes").join("llama").join("llama-server.exe");
    if managed.is_file() {
        return Some(managed);
    }
    find_on_path("llama-server.exe")
}

pub fn notes_model() -> PathBuf {
    root().join("notes").join(QWEN)
}

pub fn ffmpeg() -> Option<PathBuf> {
    let managed = root().join("tools").join("ffmpeg.exe");
    if managed.is_file() {
        return Some(managed);
    }
    find_on_path("ffmpeg.exe")
}

fn system32() -> PathBuf {
    PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into())).join("System32")
}

pub fn has_nvidia() -> bool {
    system32().join("nvcuda.dll").is_file()
}

pub fn installed(component: Component) -> bool {
    match component {
        Component::VcRuntime => ["msvcp140.dll", "vcruntime140.dll", "vcruntime140_1.dll", "vcomp140.dll"]
            .iter()
            .all(|dll| system32().join(dll).is_file()),
        Component::SpeechEngine => !whisper_servers().is_empty() && models_dir().join(VAD_MODEL).is_file(),
        Component::SpeechEngineGpu => engine_dir(true).join("whisper-server.exe").is_file(),
        Component::Model(key) => model(key).is_some_and(|m| models_dir().join(m.file).is_file()),
        Component::Ffmpeg => ffmpeg().is_some(),
        Component::Speakers => {
            diarizer().is_file()
                && speakers_dir().join("segmentation.onnx").is_file()
                && speakers_dir().join(EMBEDDING).is_file()
        }
        Component::Notes => llama_server().is_some() && notes_model().is_file(),
    }
}

pub fn label(component: Component) -> &'static str {
    match component {
        Component::VcRuntime => "Microsoft Visual C++-runtime",
        Component::SpeechEngine => "Spraakherkenning (whisper.cpp)",
        Component::SpeechEngineGpu => "NVIDIA-versnelling",
        Component::Model(key) => model(key).map_or("Spraakmodel", |m| m.name),
        Component::Ffmpeg => "FFmpeg voor audio en video",
        Component::Speakers => "Sprekers groeperen",
        Component::Notes => "Notulen (llama.cpp en Qwen)",
    }
}

pub fn size_mb(component: Component) -> u32 {
    match component {
        Component::VcRuntime => 25,
        Component::SpeechEngine => 10,
        Component::SpeechEngineGpu => 736,
        Component::Model(key) => model(key).map_or(0, |m| m.size_mb),
        Component::Ffmpeg => 119,
        Component::Speakers => 80,
        Component::Notes => 2530,
    }
}

/// Everything a new PC needs for the full experience, in install order.
pub fn recommended() -> Vec<Component> {
    let mut list = vec![Component::VcRuntime, Component::SpeechEngine];
    if installed_models().is_empty() {
        list.push(Component::Model("small"));
    }
    list.extend([Component::Ffmpeg, Component::Speakers, Component::Notes]);
    list.retain(|c| !installed(*c));
    list
}

/// Progress: a line of text and, when the size is known, a fraction.
pub type Progress<'a> = dyn Fn(&str, Option<f32>) + 'a;

fn download(url: &str, target: &Path, sha256: Option<&str>, progress: &Progress) -> Result<(), String> {
    let name = target.file_name().and_then(|n| n.to_str()).unwrap_or("bestand").to_string();
    fs::create_dir_all(target.parent().ok_or("Ongeldig doelpad")?).map_err(|e| e.to_string())?;
    let part = target.with_extension("part");
    let mut response = ureq::get(url).call().map_err(|e| match e {
        ureq::Error::HostNotFound | ureq::Error::ConnectionFailed | ureq::Error::Io(_) => {
            "De downloadserver is niet bereikbaar. Controleer je internetverbinding en probeer opnieuw.".to_string()
        }
        other => format!("Download van {name} mislukt: {other}"),
    })?;
    let total: u64 = response
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let mut reader = response.body_mut().with_config().limit(8 << 30).reader();
    let mut file = File::create(&part).map_err(|e| e.to_string())?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 256 * 1024];
    let (mut received, mut shown) = (0u64, u64::MAX);
    loop {
        let n = reader.read(&mut buffer).map_err(|e| format!("Download van {name} onderbroken: {e}"))?;
        if n == 0 {
            break;
        }
        file.write_all(&buffer[..n]).map_err(|e| format!("Opslaan mislukt: {e}"))?;
        hash.update(&buffer[..n]);
        received += n as u64;
        let step = if total > 0 { received * 200 / total } else { received >> 20 };
        if step != shown {
            shown = step;
            let text = format!("{name} · {} MB", received >> 20);
            progress(&text, (total > 0).then(|| received as f32 / total as f32));
        }
    }
    drop(file);
    if total > 0 && received != total {
        return Err(format!("Download van {name} is onvolledig."));
    }
    if let Some(expected) = sha256 {
        let actual: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
        if actual != expected {
            let _ = fs::remove_file(&part);
            return Err(format!("De checksum van {name} klopt niet."));
        }
    }
    fs::rename(&part, target).map_err(|e| e.to_string())
}

/// Unpacks a zip or tar.bz2 with the tar that ships with Windows.
fn extract(archive: &Path, into: &Path) -> Result<(), String> {
    fs::create_dir_all(into).map_err(|e| e.to_string())?;
    let status = command(system32().join("tar.exe"))
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(into)
        .status()
        .map_err(|e| format!("Uitpakken mislukt: {e}"))?;
    if status.success() { Ok(()) } else { Err("Uitpakken mislukt.".into()) }
}

/// Copies the files that match `keep` out of an extracted tree. The `.exe` goes last,
/// so a half-finished install never looks complete.
fn harvest(from: &Path, into: &Path, keep: &dyn Fn(&str) -> bool) -> Result<(), String> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.is_dir() { walk(&path, out) } else { out.push(path) }
        }
    }
    let mut files = Vec::new();
    walk(from, &mut files);
    files.retain(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| keep(&n.to_lowercase())));
    files.sort_by_key(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")));
    if files.is_empty() {
        return Err("Het pakket bevat niet de verwachte bestanden.".into());
    }
    fs::create_dir_all(into).map_err(|e| e.to_string())?;
    for file in files {
        let name = file.file_name().ok_or("Ongeldige bestandsnaam")?;
        fs::copy(&file, into.join(name)).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn package(
    url: &str,
    sha256: Option<&str>,
    into: &Path,
    keep: &dyn Fn(&str) -> bool,
    progress: &Progress,
) -> Result<(), String> {
    let work = root().join("tmp");
    let _ = fs::remove_dir_all(&work);
    let archive = work.join(url.rsplit('/').next().ok_or("Ongeldig adres")?);
    download(url, &archive, sha256, progress)?;
    progress("Uitpakken…", None);
    let result = extract(&archive, &work.join("out")).and_then(|_| harvest(&work.join("out"), into, keep));
    let _ = fs::remove_dir_all(&work);
    result
}

pub fn install(component: Component, progress: &Progress) -> Result<(), String> {
    progress(&format!("{} installeren…", label(component)), None);
    let dll_or = |exe: &'static str| move |name: &str| name.ends_with(".dll") || name == exe;
    match component {
        Component::VcRuntime => {
            let installer = root().join("tmp").join("vc_redist.x64.exe");
            download("https://aka.ms/vs/17/release/vc_redist.x64.exe", &installer, None, progress)?;
            // The address always serves the newest build, so check Microsoft's signature instead of a hash.
            let signed = command("powershell.exe")
                .args(["-NoProfile", "-NonInteractive", "-Command",
                    "$s = Get-AuthenticodeSignature -LiteralPath $env:NOTULA_FILE; if ($s.Status -eq 'Valid' -and $s.SignerCertificate.Subject -like '*O=Microsoft Corporation*') { exit 0 }; exit 1"])
                .env("NOTULA_FILE", &installer)
                .status()
                .is_ok_and(|s| s.success());
            if !signed {
                return Err("De handtekening van het Microsoft-installatieprogramma klopt niet.".into());
            }
            progress("Bevestig de Windows-melding om de runtime te installeren…", None);
            let status = command(&installer)
                .args(["/install", "/passive", "/norestart"])
                .status()
                .map_err(|e| e.to_string())?;
            let _ = fs::remove_file(&installer);
            // 3010: installed, restart recommended. 1638: a newer version is already there.
            if !matches!(status.code(), Some(0 | 3010 | 1638)) {
                return Err("De Visual C++-runtime is niet geïnstalleerd.".into());
            }
        }
        Component::SpeechEngine => {
            if !engine_dir(false).join("whisper-server.exe").is_file() {
                package(
                    &format!("{WHISPER_RELEASE}whisper-bin-x64.zip"),
                    Some("ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b"),
                    &engine_dir(false),
                    &dll_or("whisper-server.exe"),
                    progress,
                )?;
            }
            let vad = models_dir().join(VAD_MODEL);
            if !vad.is_file() {
                download(
                    &format!("https://huggingface.co/ggml-org/whisper-vad/resolve/main/{VAD_MODEL}"),
                    &vad,
                    Some("2aa269b785eeb53a82983a20501ddf7c1d9c48e33ab63a41391ac6c9f7fb6987"),
                    progress,
                )?;
            }
        }
        Component::SpeechEngineGpu => package(
            &format!("{WHISPER_RELEASE}whisper-bin-win-cuda-12.4.0-x64.zip"),
            Some("34f872ce724ca1ff0a4afca481853e5ee74250f8cb22153e499f953562846039"),
            &engine_dir(true),
            &dll_or("whisper-server.exe"),
            progress,
        )?,
        Component::Model(key) => {
            let info = model(key).ok_or("Onbekend model")?;
            download(&format!("{WHISPER_MODELS}{}", info.file), &models_dir().join(info.file), Some(info.sha256), progress)?;
        }
        Component::Ffmpeg => package(
            "https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip",
            Some("b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd"),
            &root().join("tools"),
            &|name| name == "ffmpeg.exe",
            progress,
        )?,
        Component::Speakers => {
            if !diarizer().is_file() {
                package(
                    &format!("{SHERPA}v2.0.4/{SHERPA_DIR}.tar.bz2"),
                    Some("156c0bc9d11c2e487988af145b1884e52b407930e4fbe5f0ff16fb65c7a639a8"),
                    &root().join("sherpa"),
                    &dll_or("sherpa-onnx-offline-speaker-diarization.exe"),
                    progress,
                )?;
            }
            let dir = speakers_dir();
            if !dir.join("segmentation.onnx").is_file() {
                let work = root().join("tmp");
                let archive = work.join("segmentation.tar.bz2");
                download(
                    &format!("{SHERPA}speaker-segmentation-models/sherpa-onnx-pyannote-segmentation-3-0.tar.bz2"),
                    &archive,
                    None,
                    progress,
                )?;
                extract(&archive, &work.join("seg"))?;
                let source = work.join("seg").join("sherpa-onnx-pyannote-segmentation-3-0").join("model.int8.onnx");
                check_file(&source, "d582f4b4c6b48205de7e0643c57df0df5615a3c176189be3fc461e9d18827b5d")?;
                fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                fs::copy(&source, dir.join("segmentation.onnx")).map_err(|e| e.to_string())?;
                let _ = fs::remove_dir_all(&work);
            }
            if !dir.join(EMBEDDING).is_file() {
                download(
                    &format!("{SHERPA}speaker-recongition-models/{EMBEDDING}"),
                    &dir.join(EMBEDDING),
                    Some("ad4a1802485d8b34c722d2a9d04249662f2ece5d28a7a039063ca22f515a789e"),
                    progress,
                )?;
            }
        }
        Component::Notes => {
            if llama_server().is_none() {
                package(
                    "https://github.com/ggml-org/llama.cpp/releases/download/b13043/llama-b13043-bin-win-cpu-x64.zip",
                    Some("cda6bd83045242f4d1490bc7ff7bf44720db61e71175d23a67c7a86cc5d57886"),
                    &root().join("notes").join("llama"),
                    &dll_or("llama-server.exe"),
                    progress,
                )?;
            }
            if !notes_model().is_file() {
                download(
                    &format!("https://huggingface.co/unsloth/Qwen3-4B-Instruct-2507-GGUF/resolve/a06e946/{QWEN}"),
                    &notes_model(),
                    Some("3605803b982cb64aead44f6c1b2ae36e3acdb41d8e46c8a94c6533bc4c67e597"),
                    progress,
                )?;
            }
        }
    }
    if installed(component) {
        Ok(())
    } else {
        Err(format!("{} is na installatie niet gevonden.", label(component)))
    }
}

fn check_file(path: &Path, sha256: &str) -> Result<(), String> {
    let bytes = fs::read(path).map_err(|e| e.to_string())?;
    let actual: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    if actual == sha256 { Ok(()) } else { Err("De checksum van het sprekermodel klopt niet.".into()) }
}

fn shortcut_target() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default())
        .join("Programs")
        .join("Notula")
        .join("Notula.exe")
}

pub fn app_installed() -> bool {
    shortcut_target().is_file()
}

/// Copies this program to the user's Programs folder and adds it to the Start menu.
pub fn install_app() -> Result<(), String> {
    let current = std::env::current_exe().map_err(|e| e.to_string())?;
    let target = shortcut_target();
    if current != target {
        fs::create_dir_all(target.parent().ok_or("Ongeldig pad")?).map_err(|e| e.to_string())?;
        fs::copy(&current, &target).map_err(|e| format!("Kopiëren mislukt: {e}"))?;
    }
    let script = "$w = New-Object -ComObject WScript.Shell; \
        $s = $w.CreateShortcut((Join-Path $env:APPDATA 'Microsoft\\Windows\\Start Menu\\Programs\\Notula.lnk')); \
        $s.TargetPath = $env:NOTULA_TARGET; $s.WorkingDirectory = Split-Path $env:NOTULA_TARGET; $s.Save()";
    let ok = command("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("NOTULA_TARGET", &target)
        .status()
        .is_ok_and(|s| s.success());
    if ok { Ok(()) } else { Err("De snelkoppeling kon niet worden gemaakt.".into()) }
}
