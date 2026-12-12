import io
import json
from unittest import TestCase
from unittest.mock import patch

from meeting_assistant.llama_notes import extract, summarize_with_request
from meeting_assistant.transcription import TranscriptSegment


class GroundedNotesTests(TestCase):
    def test_discards_invented_quotes_and_unverified_owners(self):
        rows = [TranscriptSegment(4, 9, "We leveren het rapport op vrijdag.", "meeting")]
        response = {
            "points": [],
            "decisions": [{"text": "Budget goedgekeurd", "segment": 0, "quote": "Het budget is goedgekeurd."}],
            "actions": [{"text": "Rapport opleveren", "segment": 0, "quote": rows[0].text,
                         "deadline": "vrijdag", "owner": "Anna"}],
        }
        with patch("meeting_assistant.llama_notes.extract", return_value=response):
            notes = summarize_with_request(rows, lambda _: None, None)
        self.assertEqual(notes.decisions, [])
        self.assertIsNone(notes.action_items[0].owner)
        self.assertEqual(notes.action_items[0].deadline, "vrijdag")
        self.assertEqual(notes.action_items[0].source_start, 4)

    def test_chat_request_uses_schema_and_decodes_llama_response(self):
        def request(path, data, timeout):
            self.assertEqual(path, "v1/chat/completions")
            self.assertEqual(data["response_format"]["type"], "json_schema")
            self.assertEqual(data["messages"][1]["role"], "user")
            content = json.dumps({"points": [], "decisions": [], "actions": []})
            return io.BytesIO(json.dumps({"choices": [
                {"finish_reason": "stop", "message": {"content": content}}
            ]}).encode())
        self.assertEqual(extract([], request)["actions"], [])
