import unittest
import os
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from meeting_assistant.transcription import TranscriptSegment, merge_timeline, discover_models


class TranscriptTests(unittest.TestCase):
    def test_merge_orders_by_timestamp_and_preserves_distinct_overlap(self):
        items = [TranscriptSegment(2, 3, "Hallo", "mic"), TranscriptSegment(1, 4, "Andere zin", "meeting")]
        self.assertEqual([x.start for x in merge_timeline(items)], [1, 2])

    def test_merge_collapses_matching_echo(self):
        items = [TranscriptSegment(1, 2, "Goedemorgen allemaal", "mic"), TranscriptSegment(1.2, 2.1, "Goedemorgen allemaal", "meeting")]
        merged = merge_timeline(items)
        self.assertEqual(len(merged), 1)
        self.assertEqual(merged[0].source, "mic+meeting")

    def test_model_discovery_never_requires_network(self):
        models = discover_models()
        self.assertTrue(all(model.local for model in models))

    def test_discovers_cached_faster_whisper_model_bin(self):
        with TemporaryDirectory(dir=Path(__file__).resolve().parents[1]) as temp:
            root = Path(temp) / "hub" / "models--Systran--faster-whisper-large-v3" / "snapshots" / "abc"
            root.mkdir(parents=True)
            (root / "model.bin").write_bytes(b"local")
            with patch("pathlib.Path.home", return_value=Path(temp)), patch.dict(os.environ, {"HF_HOME": temp, "TORCH_HOME": str(Path(temp) / "torch"), "LOCALAPPDATA": str(Path(temp) / "none")}):
                found = discover_models()
            self.assertEqual(found[0].engine, "faster-whisper")
            self.assertEqual(found[0].name, "Systran/faster-whisper-large-v3")


if __name__ == "__main__":
    unittest.main()
