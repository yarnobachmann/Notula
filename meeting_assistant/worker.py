from __future__ import annotations

import importlib.util
import json
import sys
from pathlib import Path
from .local_models import install, label_speakers, make_diarizer, speaker_ready, refresh_runtime
from .transcription import Transcriber, discover_models, merge_timeline
from .minutes import MeetingMinutes
from . import llama_notes, llama_runtime


def emit(value):
    print(json.dumps(value, ensure_ascii=True), flush=True)


def run(input_stream=sys.stdin):
    transcriber = None
    diarize = False
    collected = []
    labeled = 0
    diarizer = None

    def analyze(path, source, offset=0, final=False):
        nonlocal diarizer, labeled
        segments = transcriber.transcribe(path, source, offset)
        if final and diarize and source != "mic" and segments:
            try:
                emit({"type": "progress", "message": "Stemmen lokaal vergelijken · " + source})
                if diarizer is None:
                    diarizer = make_diarizer()
                try:
                    from faster_whisper.audio import decode_audio
                except ImportError:
                    from whisper.audio import load_audio as decode_whisper
                    samples = decode_whisper(path, sr=diarizer.sample_rate)
                else:
                    Transcriber._patch_pyav_open_compatibility()
                    samples = decode_audio(path, sampling_rate=diarizer.sample_rate)
                turns = diarizer.process(samples).sort_by_start_time()
                label_speakers(segments, turns, offset)
                labeled += sum(row.speaker is not None for row in segments)
            except Exception as exc:
                emit({"type": "warning", "message": f"Sprekers konden niet worden verdeeld: {exc}"})
        return segments

    for raw in input_stream:
        kind = None
        try:
            message = json.loads(raw)
            kind = message.get("type")
            if kind == "notes_status":
                emit({"type": "notes_status", "status": llama_runtime.status()})
            elif kind in {"configure", "models"}:
                if kind == "configure":
                    transcriber = Transcriber(message.get("model"), message.get("language", "nl"),
                                              message.get("task", "transcribe"))
                    collected.clear()
                    diarize = bool(message.get("diarize")) and speaker_ready()
                refresh_runtime()
                models = [m.__dict__ for m in discover_models() if importlib.util.find_spec(
                    "faster_whisper" if m.engine == "faster-whisper" else "whisper") is not None]
                emit({"type": "model_list", "models": models,
                      "speaker_ready": speaker_ready()})
            elif kind in {"transcribe_chunk", "finalize", "transcribe_files"}:
                if transcriber is None:
                    transcriber = Transcriber(message.get("model"), message.get("language", "nl"),
                                              message.get("task", "transcribe"))
                if kind == "transcribe_chunk":
                    segments = analyze(message["path"], message["source"], float(message.get("offset", 0)))
                    collected.extend(segments)
                    for segment in segments:
                        emit({"type": "segment", "segment": segment.to_dict()})
                    continue
                rows = []
                labeled = 0
                media = {}
                if kind == "finalize":
                    for track in message.get("tracks", []):
                        emit({"type": "progress", "message": "Eindtranscriptie verwerken"})
                        rows.extend(analyze(track["path"], track["source"], float(track.get("offset", 0)), True))
                    rows = merge_timeline(rows or collected)
                else:
                    paths = message.get("paths", [])
                    seen = set()
                    for index, path in enumerate(paths, 1):
                        name = Path(path).name
                        if name in seen:
                            name = f"{name} ({index})"
                        seen.add(name)
                        media[name] = path
                        emit({"type": "progress", "message": f"Bestand {index} van {len(paths)} · {name}"})
                        segments = analyze(path, name, final=True)
                        rows.extend(segments)
                        for segment in segments:
                            emit({"type": "segment", "segment": segment.to_dict()})
                emit({"type": "final_result", "segments": [s.to_dict() for s in rows], "labeled": labeled, "diarized": diarize, "media": media})
            elif kind == "notes":
                from .transcription import TranscriptSegment
                rows = [TranscriptSegment(**{key: value for key, value in row.items() if key != "speaker_name"})
                        for row in message["segments"]]
                if not rows:
                    notes = MeetingMinutes("Geen spraak herkend.", [], [], [])
                else:
                    notes = llama_notes.summarize(rows, lambda text: emit({"type": "progress", "message": text}))
                emit({"type": "notes_result", "minutes": notes.to_dict()})
            elif kind == "cancel":
                collected.clear()
                emit({"type": "cancelled"})
            elif kind == "quit":
                return
            else:
                emit({"type": "error", "message": f"Onbekend worker-commando: {kind}"})
        except Exception as exc:
            emit({"type": "error", "command": kind, "message": f"{type(exc).__name__}: {exc}"})


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--install":
        try:
            install(sys.argv[2], lambda text: emit({"type": "install_progress", "message": text}))
        except Exception as exc:
            print(str(exc), file=sys.stderr)
            raise SystemExit(1)
    else:
        run()
