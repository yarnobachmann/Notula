# Live Teams Desktop Assistant Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the upload webpage with a Windows desktop app that records microphone and Teams audio locally, shows a live transcript, reads Teams' visible speaker names when possible, and produces a full transcript and structured draft minutes.

**Architecture:** Build the native UI, WASAPI capture, and Teams UI Automation integration in C# WinForms using installed Windows/.NET Framework interfaces, with no new downloaded dependencies. Keep speech recognition and local notes generation in a Python worker that uses the Whisper and Transformers packages already installed on this PC. Save mic and loopback to separate WAV tracks, show chunked live transcription, and run a full-track pass at Stop.

**Tech Stack:** C#/.NET Framework 4.x WinForms and WASAPI/UI Automation COM APIs, Python 3.13, installed faster-whisper/openai-whisper and Transformers/Qwen caches, Python `unittest`.

**Spec:** `docs/superpowers/specs/2026-11-12-live-teams-notulen-design.md`

## Global Constraints

- Windows desktop application; no browser UI and no meeting bot joins the call.
- Microphone and selected Windows output are captured simultaneously to separate local WAV tracks.
- Audio/transcripts stay local; no external AI provider is called.
- Teams name attribution is best effort and falls back to neutral labels when uncertain.
- Existing local Whisper models are preferred; do not download model weights.
- Retain unfinished session audio for crash recovery; make post-processing audio retention a visible user choice.
- Do not install packages or create branches/commits; use the installed .NET compiler and Python packages.

## Review Focus

- Missing, busy, or disconnected audio devices must prevent start or show a recoverable error, never report silent recording as healthy. **Test:** `--audio-check` reports default endpoints and a missing-endpoint fixture returns a named failure.
- Speaker echo from room speakers can make one sentence appear on both tracks. **Test:** merge matching overlapping segments once while preserving distinct overlapping speech.
- Teams UIA can expose no name, a stale indicator, or a hidden Chrome tab. **Test:** parser returns no identity and preserves neutral labels on absent, stale, and ambiguous UIA fixtures.
- Whisper/Qwen can be absent, fail to load, or run too slowly. **Test:** worker emits a clear engine error, cancels cleanly, and falls back to extractive notes without network calls.
- Long recordings can be interrupted or exceed disk space. **Test:** session metadata recovers an unfinished recording and disk-write failure never claims a completed session.

---

## File Structure

- `app/Program.cs`: WinForms entry point, compile/self-check modes, starts the Python worker.
- `app/MainForm.cs`: Dutch desktop controls, transcript/minutes tabs, meters, model/language selection, retention and exports.
- `app/WasapiCapture.cs`: endpoint enumeration, mic and loopback capture, chunk WAV writer, level callbacks.
- `app/SessionStore.cs`: per-meeting metadata, recovery state and audio retention.
- Teams UI Automation speaker-name mapping is a deferred follow-up; the first version does not infer names from the audio or the UI.
- `meeting_assistant/worker.py`: newline-delimited JSON worker protocol.
- `meeting_assistant/transcription.py`: model discovery, chunked live ASR, full-track pass and timeline merge.
- `meeting_assistant/minutes.py`: conservative extractive draft minutes. Local Qwen support is deferred until model compatibility and runtime are confirmed.
- `tests/`: Python `unittest` tests and C# self-check/compile commands.
- `requirements.txt`, `start.bat`, `README.md`: installed-model expectations, native build/launch, privacy and use.
- Remove `static/index.html`; replace the old Flask `app.py` workflow.

## Tasks

### Task 1: Native WinForms shell and build

**Files:**
- Create: `app/Program.cs`
- Create: `app/MainForm.cs`
- Modify: `start.bat`
- Modify: `requirements.txt`
- Delete: `static/index.html`
- Test: C# `--self-test` path

**Interfaces:**
- `Program.Main(string[] args) -> int` runs normal UI, `--self-test`, or `--audio-check`.
- `MainForm()`, `SetState(AppState state)`, `AppendTranscript(TranscriptSegment segment)`, and `ShowMinutes(MeetingMinutes minutes)`.
- States: `Idle`, `Recording`, `Finalizing`, `Ready`, `Error`.

- [x] Build the Dutch WinForms shell and `start.bat` with the installed .NET Framework compiler; `--self-test` verifies actual initial button states.

### Task 2: WASAPI mic/loopback capture and recoverable sessions

**Files:**
- Create: `app/WasapiCapture.cs`
- Create: `app/SessionStore.cs`
- Test: C# `--audio-check` / `--capture-check` modes

**Interfaces:**
- `AudioEndpoint(string id, string name, DataFlow flow)`.
- `WasapiCapture.ListEndpoints() -> List<AudioEndpoint>`.
- `WasapiCapture.Start(string microphoneId, string renderId, Session session)`, `Pause()`, `Resume()`, `Stop()`; emits `AudioLevel(source, rms)` and `ChunkReady(source, wavPath, offsetSeconds)`.
- `Session(id, title, root, startedAt, state, microphonePath, meetingPath, keepAudio)`.
- `SessionStore.Create(root, title)`, `Recoverable(root)`, `MarkInterrupted(id)`, `Finish(id, keepAudio)`.

- [x] Capture the Windows default microphone and render loopback concurrently using Core Audio shared-mode streams; rotate 10-second WAV batches and assemble complete WAVs at Stop.
- [x] Verify endpoint enumeration and actual capture on this PC with `--audio-check` and `--capture-check 2`.

### Task 3: Python live and final Whisper worker

**Files:**
- Create: `meeting_assistant/__init__.py`
- Create: `meeting_assistant/worker.py`
- Create: `meeting_assistant/transcription.py`
- Test: `tests/test_transcription.py`

**Interfaces:**
- `TranscriptSegment(start: float, end: float, text: str, source: str, speaker: str | None = None, confidence: float | None = None)`.
- `ModelOption(name: str, engine: str, pathOrId: str, local: bool)`.
- `discover_models() -> list[ModelOption]`.
- Worker stdin/stdout protocol: one JSON object per line with `type` values `configure`, `transcribe_chunk`, `finalize`, `cancel`, `quit`; stdout events `model_list`, `segment`, `final_result`, `error`.
- `merge_timeline(segments: Sequence[TranscriptSegment]) -> list[TranscriptSegment]`.

- [x] Implement local cache detection, persistent JSON-lines worker, 10-second live batches, full-spoor pass, timestamp merging and matching echo suppression.
- [x] Add a compatibility shim for the installed PyAV version and verify processing with a cached Whisper model and a WAV smoke fixture.

### Task 4: Teams active-speaker attribution through UI Automation (deferred)

**Files:**
- Create: `app/TeamsSpeakerWatcher.cs`
- Test: C# self-check fixture cases

**Interfaces:**
- `SpeakerInterval(startSeconds, endSeconds, name, confidence)`.
- `TeamsSpeakerWatcher.Start(string windowTitleHint)`, `Stop()`, and `Snapshot(long audioPosition)`.
- `AttributeSegments(segments, intervals)` attaches names only when the UI active-speaker ring and loopback audio agree; fallback name is `Onbekende deelnemer`.

- [ ] Only resume this task when the Teams UI exposes a reliable active-speaker signal through Windows accessibility APIs. Current version uses neutral source labels and does not claim person-level diarization.

### Task 5: Structured local meeting minutes and text exports

**Files:**
- Create: `meeting_assistant/minutes.py`
- Create: `meeting_assistant/export.py`
- Test: `tests/test_minutes.py`
- Test: `tests/test_export.py`

**Interfaces:**
- `NoteItem(text: str, source_start: float | None, owner: str | None, deadline: str | None)`.
- `MeetingMinutes(summary: str, decisions: list[NoteItem], action_items: list[NoteItem], uncertainties: list[str])`.
- `generate_minutes(segments, local_model_path) -> MeetingMinutes`.
- `export_markdown(session, minutes, segments) -> str`; `export_transcript_txt(segments) -> str`.

- [x] Implement and test conservative extractive summary, decision/action detection, timestamped transcript output, and Markdown/text exports.
- [ ] Add optional local Qwen structured generation after a no-download compatibility and performance check on this PC.

### Task 6: Connect native UI, documents, and end-to-end verification

**Files:**
- Modify: `app/Program.cs`
- Modify: `app/MainForm.cs`
- Modify: `app/WasapiCapture.cs`
- Modify: `app/TeamsSpeakerWatcher.cs`
- Modify: `meeting_assistant/worker.py`
- Modify: `README.md`
- Modify: `obsidian brain/Project Context.md`
- Test: `tests/test_workflow.py`

**Interfaces:**
- WinForms starts/stops both capture streams, forwards chunks to the worker, displays segments and meter levels, then shows final transcript/minutes and exports.
- Audio device controls list Windows Core Audio endpoints, preselect the current defaults, and pass the selected endpoint IDs into the two WASAPI streams. The app does not open or join a meeting.

- [x] Wire the GUI to WASAPI and the worker; add live/final transcript, draft notes, HTTPS Chrome link opener, and audio-retention toggle; remove Flask launch path.
- [x] Test Python behavior, model load/transcribe smoke, C# compile/self-test, device enumeration, and two-source capture smoke.
- [x] Update README and project context with device defaults, privacy boundary, and current diarization limitation.
