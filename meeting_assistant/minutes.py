from __future__ import annotations

from dataclasses import dataclass, asdict, field
import re
from .transcription import TranscriptSegment


@dataclass
class NoteItem:
    text: str
    source_start: float | None = None
    owner: str | None = None
    deadline: str | None = None
    evidence: str | None = None
    source: str | None = None


@dataclass
class MeetingMinutes:
    summary: str
    decisions: list[NoteItem]
    action_items: list[NoteItem]
    uncertainties: list[str]
    points: list[NoteItem] = field(default_factory=list)

    def to_dict(self):
        return asdict(self)


ACTION = re.compile(r"\b(moet(en)?|actie|afspreken|zorgen dat|oppakken|uitzoeken|to-do|deadline)\b", re.I)
DECISION = re.compile(r"\b(besloten|besluit|we spreken af|akkoord|gekozen voor)\b", re.I)


def extractive_minutes(segments: list[TranscriptSegment]) -> MeetingMinutes:
    lines = [s for s in segments if s.text.strip()]
    if not lines:
        return MeetingMinutes("Geen transcriptie beschikbaar.", [], [], ["Er is geen bruikbare transcriptie."])
    decisions, actions = [], []
    for seg in lines:
        sentence = seg.text.strip()
        item = NoteItem(sentence, seg.start)
        if ACTION.search(sentence):
            actions.append(item)
        if DECISION.search(sentence):
            decisions.append(item)
    summary_parts = []
    seen = set()
    for seg in lines:
        sentence = seg.text.strip()
        key = sentence.casefold()
        if key not in seen:
            summary_parts.append(sentence)
            seen.add(key)
        if len(summary_parts) == 5:
            break
    summary = " ".join(summary_parts)
    return MeetingMinutes(summary, decisions, actions, ["Conceptnotulen: controleer namen, afspraken en deadlines."])


def generate_minutes(segments: list[TranscriptSegment], local_model_path: str | None = None) -> MeetingMinutes:
    # Conservative offline fallback. The worker may add local model support when a compatible cache is available.
    return extractive_minutes(segments)
