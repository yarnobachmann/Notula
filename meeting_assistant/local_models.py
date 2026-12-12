"""Explicit model installation and offline speaker analysis."""
from pathlib import Path
import importlib.util
import os
import shutil
import subprocess
import sys
import tarfile
import urllib.request

ROOT = Path(os.environ.get("NOTULA_MODEL_DIR") or Path(os.environ.get("LOCALAPPDATA", Path.home())) / "Notula" / "models")
SPEAKERS = ROOT / "speakers"
RUNTIME = ROOT / "runtime"
def refresh_runtime():
    if RUNTIME.is_dir() and str(RUNTIME) not in sys.path:
        sys.path.insert(0, str(RUNTIME))
    importlib.invalidate_caches()


refresh_runtime()

RELEASES = "https://github.com/k2-fsa/sherpa-onnx/releases/download/"
EMBEDDING = "nemo_en_titanet_small.onnx"
ARCHIVE = "sherpa-onnx-pyannote-segmentation-3-0"
WHISPER = {"tiny": "tiny", "small": "small", "large": "large-v3"}


def speaker_ready():
    refresh_runtime()
    return (importlib.util.find_spec("sherpa_onnx") is not None
            and all((SPEAKERS / name).is_file() for name in ("segmentation.onnx", EMBEDDING)))


def download(url, target, progress):
    pending = target.with_suffix(target.suffix + ".part")
    with urllib.request.urlopen(url, timeout=60) as response, pending.open("wb") as file:
        total = int(response.headers.get("Content-Length", 0))
        received, last = 0, -1
        while block := response.read(256 * 1024):
            file.write(block)
            received += len(block)
            percent = received * 100 // total if total else received // (1024 * 1024)
            if percent != last:
                unit = "%" if total else " MB"
                progress(f"{target.name} · {percent}{unit}")
                last = percent
    pending.replace(target)


def install(key, progress=print):
    if key == "notes":
        from .llama_runtime import install as install_notes
        install_notes(progress)
        return
    ROOT.mkdir(parents=True, exist_ok=True)
    package = "sherpa-onnx" if key == "speakers" else "faster-whisper"
    if importlib.util.find_spec(package.replace("-", "_")) is None:
        progress("Python-runtime installeren · " + package)
        subprocess.run([sys.executable, "-m", "pip", "install", "--retries", "1", "--timeout", "15",
                        "--target", str(RUNTIME), package], check=True, stdout=sys.stderr)
        refresh_runtime()
    if key == "speakers":
        SPEAKERS.mkdir(exist_ok=True)
        model = SPEAKERS / "segmentation.onnx"
        if not model.is_file():
            archive = SPEAKERS / (ARCHIVE + ".tar.bz2")
            download(RELEASES + "speaker-segmentation-models/" + archive.name, archive, progress)
            pending = model.with_suffix(".part")
            with tarfile.open(archive, "r:bz2") as bundle:
                member = next(m for m in bundle if m.isfile() and Path(m.name).name == "model.int8.onnx")
                with bundle.extractfile(member) as source, pending.open("wb") as output:
                    shutil.copyfileobj(source, output)
            pending.replace(model)
            archive.unlink()
        if not (SPEAKERS / EMBEDDING).is_file():
            download(RELEASES + "speaker-recongition-models/" + EMBEDDING, SPEAKERS / EMBEDDING, progress)
        progress("Sprekermodel lokaal laden en controleren")
        make_diarizer()
    else:
        progress("Whisper downloaden via Hugging Face")
        from huggingface_hub import snapshot_download
        snapshot_download("Systran/faster-whisper-" + WHISPER[key], token=False,
                          endpoint="https://huggingface.co",
                          allow_patterns=["config.json", "model.bin", "tokenizer.json",
                                          "vocabulary.*", "preprocessor_config.json"])


def make_diarizer():
    import sherpa_onnx as sherpa
    config = sherpa.OfflineSpeakerDiarizationConfig(
        segmentation=sherpa.OfflineSpeakerSegmentationModelConfig(
            pyannote=sherpa.OfflineSpeakerSegmentationPyannoteModelConfig(
                model=str(SPEAKERS / "segmentation.onnx")), num_threads=2),
        embedding=sherpa.SpeakerEmbeddingExtractorConfig(
            model=str(SPEAKERS / EMBEDDING), num_threads=2),
        clustering=sherpa.FastClusteringConfig(num_clusters=-1, threshold=0.5),
        min_duration_on=0.3, min_duration_off=0.5,
    )
    if not config.validate():
        raise RuntimeError("Het sprekermodel is onvolledig.")
    return sherpa.OfflineSpeakerDiarization(config)


def label_speakers(segments, turns, offset=0):
    names = {}
    for turn in sorted(turns, key=lambda row: row.start):
        names.setdefault(turn.speaker, f"Spreker {len(names) + 1}")
    for segment in segments:
        overlap = {}
        for turn in turns:
            seconds = min(segment.end, turn.end + offset) - max(segment.start, turn.start + offset)
            if seconds > 0:
                overlap[turn.speaker] = overlap.get(turn.speaker, 0) + seconds
        ordered = sorted(overlap, key=overlap.get, reverse=True)
        if not ordered:
            continue
        winner = overlap[ordered[0]]
        runner_up = overlap[ordered[1]] if len(ordered) > 1 else 0
        if winner >= 0.55 * (segment.end - segment.start) and winner > 1.5 * runner_up:
            segment.speaker = names[ordered[0]]
