import unittest

from meeting_assistant.export import export_markdown, export_transcript_txt
from meeting_assistant.minutes import MeetingMinutes
from meeting_assistant.transcription import TranscriptSegment


class ExportTests(unittest.TestCase):
    def test_export_contains_timestamps_and_source(self):
        segments = [TranscriptSegment(1.25, 2, "Start", "meeting")]
        self.assertIn("[00001.2s] meeting: Start", export_transcript_txt(segments))
        self.assertIn("# Stand-up", export_markdown("Stand-up", MeetingMinutes("Kort", [], [], []), segments))


if __name__ == "__main__":
    unittest.main()
