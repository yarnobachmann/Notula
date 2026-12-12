from types import SimpleNamespace
import unittest

from meeting_assistant.local_models import label_speakers
from meeting_assistant.transcription import TranscriptSegment


class SpeakerLabelsTest(unittest.TestCase):
    def test_labels_repeated_speaker_and_leaves_mixed_segment_unassigned(self):
        turns = [SimpleNamespace(speaker=speaker, start=start, end=end)
                 for speaker, start, end in [(4, 0, 3), (2, 3, 5), (4, 5, 7)]]
        segments = [TranscriptSegment(start, end, "spraak", "meeting")
                    for start, end in [(1, 2), (3, 4), (5, 6), (2, 4)]]
        label_speakers(segments, turns)
        self.assertEqual([row.speaker for row in segments],
                         ["Spreker 1", "Spreker 2", "Spreker 1", None])
