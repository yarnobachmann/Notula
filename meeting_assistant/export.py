from .minutes import MeetingMinutes
from .transcription import TranscriptSegment


def export_transcript_txt(segments: list[TranscriptSegment]) -> str:
    return "\n".join(f"[{s.start:07.1f}s] {s.speaker or s.source}: {s.text}" for s in segments)


def export_markdown(title: str, minutes: MeetingMinutes, segments: list[TranscriptSegment]) -> str:
    def items(rows):
        if not rows:
            return "- Geen punten vastgelegd."
        return "\n".join(f"- {x.text}" + (f" (eigenaar: {x.owner})" if x.owner else "") + (f" (deadline: {x.deadline})" if x.deadline else "") for x in rows)
    return (f"# {title}\n\n## Samenvatting\n\n{minutes.summary}\n\n## Besluiten\n\n{items(minutes.decisions)}"
            f"\n\n## Actiepunten\n\n{items(minutes.action_items)}\n\n## Onzekerheden\n\n" + items([type("X", (), {"text": x, "owner": None, "deadline": None}) for x in minutes.uncertainties])
            + "\n\n## Transcriptie\n\n" + export_transcript_txt(segments) + "\n")
