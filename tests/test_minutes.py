import unittest

from meeting_assistant.minutes import extractive_minutes
from meeting_assistant.transcription import TranscriptSegment


class MinutesTests(unittest.TestCase):
    def test_extracts_action_without_inventing_owner_or_deadline(self):
        notes = extractive_minutes([TranscriptSegment(3, 4, "We moeten de planning nog aanpassen", "meeting")])
        self.assertTrue(notes.action_items)
        self.assertIsNone(notes.action_items[0].owner)
        self.assertIsNone(notes.action_items[0].deadline)

    def test_empty_input_is_valid(self):
        self.assertEqual(extractive_minutes([]).summary, "Geen transcriptie beschikbaar.")


if __name__ == "__main__":
    unittest.main()
