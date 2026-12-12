from __future__ import annotations

from dataclasses import dataclass, asdict
from pathlib import Path
import os
import re
from typing import Sequence


@dataclass
class TranscriptSegment:
    start: float
    end: float
    text: str
    source: str
    speaker: str | None = None
    confidence: float | None = None

    def to_dict(self):
        return asdict(self)


@dataclass
class ModelOption:
    name: str
    engine: str
    pathOrId: str
    local: bool = True


def discover_models() -> list[ModelOption]:
    found: list[ModelOption] = []
    hf = Path(os.environ.get("HF_HOME", Path.home() / ".cache" / "huggingface")) / "hub"
    if hf.exists():
        for model_dir in hf.glob("models--*whisper*"):
            snapshots = model_dir / "snapshots"
            if snapshots.exists():
                for snapshot in snapshots.iterdir():
                    if snapshot.is_dir() and (any(snapshot.glob("*.safetensors")) or (snapshot / "model.bin").exists()):
                        name = model_dir.name.removeprefix("models--").replace("--", "/")
                        found.append(ModelOption(name, "faster-whisper", str(snapshot)))
    whisper_dirs = [Path(os.environ.get("TORCH_HOME", Path.home() / ".cache" / "torch")) / "hub" / "checkpoints",
                    Path.home() / ".cache" / "whisper"]
    for whisper_dir in whisper_dirs:
        if whisper_dir.exists():
            for file in whisper_dir.glob("*.pt"):
                if file.stem in {"tiny", "base", "small", "medium", "large", "large-v2", "large-v3"}:
                    found.append(ModelOption(file.stem, "openai-whisper", str(file)))
    # faster-whisper may be installed with a model cache in a non-default user path.
    for root in (Path.home() / ".cache" / "huggingface", Path(os.environ.get("LOCALAPPDATA", "")) / "huggingface"):
        if root.exists():
            for model_dir in root.glob("hub/models--*whisper*"):
                for snapshot in (model_dir / "snapshots").glob("*") if (model_dir / "snapshots").exists() else ():
                    if any(snapshot.glob("*.safetensors")) or (snapshot / "model.bin").exists():
                        name = model_dir.name.removeprefix("models--").replace("--", "/")
                        candidate = ModelOption(name, "faster-whisper", str(snapshot))
                        if candidate.pathOrId not in {m.pathOrId for m in found}:
                            found.append(candidate)
    return sorted(found, key=lambda m: (m.engine != "faster-whisper", m.name.lower()))


def merge_timeline(segments: Sequence[TranscriptSegment]) -> list[TranscriptSegment]:
    ordered = sorted((s for s in segments if s.text.strip()), key=lambda s: (s.start, s.end))
    result: list[TranscriptSegment] = []
    for segment in ordered:
        text = re.sub(r"\s+", " ", segment.text).strip().casefold()
        duplicate_index = next((i for i, old in enumerate(result)
                               if old.source != segment.source
                               and abs(old.start - segment.start) <= 1.5
                               and abs(old.end - segment.end) <= 2.0
                               and re.sub(r"\s+", " ", old.text).strip().casefold() == text), None)
        if duplicate_index is not None:
            old = result[duplicate_index]
            old.source = "+".join(dict.fromkeys((old.source + "+" + segment.source).split("+")))
            if old.speaker is None:
                old.speaker = segment.speaker
            continue
        result.append(segment)
    return result


class Transcriber:
    def __init__(self, model: str | None = None, language: str = "nl", task: str = "transcribe"):
        self.language = language or None
        self.task = "translate" if task == "translate" else "transcribe"
        self.model_path = model
        self.engine = None
        self.model = None

    def load(self):
        if self.engine:
            return
        options = discover_models()
        if self.model_path:
            selected = next((m for m in options if m.pathOrId == self.model_path or m.name == self.model_path), None)
        else:
            selected = options[0] if options else None
        if not selected:
            raise RuntimeError("Geen lokaal Whisper-model gevonden. Controleer of het model in de cache staat.")
        self.engine = selected.engine
        if self.engine == "faster-whisper":
            from faster_whisper import WhisperModel
            self.model = WhisperModel(selected.pathOrId, device="cpu", compute_type="int8")
        else:
            import whisper
            self.model = whisper.load_model(selected.pathOrId, device="cpu")

    def transcribe(self, path: str, source: str, offset: float = 0) -> list[TranscriptSegment]:
        self.load()
        if self.engine == "faster-whisper":
            self._patch_pyav_open_compatibility()
            rows, _ = self.model.transcribe(path, language=None if self.task == "translate" else self.language,
                                             task=self.task, beam_size=5, vad_filter=True)
            return [TranscriptSegment(float(r.start) + offset, float(r.end) + offset, r.text.strip(), source,
                                      confidence=max(0.0, min(1.0, 1 + float(r.avg_logprob) / 5))) for r in rows if r.text.strip()]
        result = self.model.transcribe(path, language=None if self.task == "translate" else self.language,
                                       task=self.task, fp16=False, verbose=False)
        return [TranscriptSegment(float(r["start"]) + offset, float(r["end"]) + offset, r["text"].strip(), source)
                for r in result.get("segments", []) if r["text"].strip()]

    @staticmethod
    def _patch_pyav_open_compatibility():
        # Some installed PyAV versions do not accept the metadata_errors keyword
        # that newer faster-whisper versions pass to av.open.
        try:
            import av
            if getattr(av.open, "_notula_compatible", False):
                return
            original = av.open
            def compatible_open(*args, **kwargs):
                kwargs.pop("metadata_errors", None)
                return original(*args, **kwargs)
            compatible_open._notula_compatible = True
            av.open = compatible_open
        except ImportError:
            pass
