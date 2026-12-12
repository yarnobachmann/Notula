import tempfile
import unittest
from pathlib import Path

from meeting_assistant.transcription import Transcriber, discover_models


class LocalModelSmokeTests(unittest.TestCase):
    def test_first_cached_model_can_load_and_process_short_silence(self):
        models = discover_models()
        if not models:
            self.skipTest("Geen lokaal Whisper-model gevonden")
        try:
            import soundfile as sf
            import numpy as np
        except ImportError:
            self.skipTest("soundfile en numpy ontbreken voor de smoke-fixture")
        with tempfile.TemporaryDirectory(dir=Path(__file__).resolve().parents[1]) as temp:
            wav = Path(temp) / "silence.wav"
            sf.write(wav, np.zeros(16000, dtype="float32"), 16000)
            segments = Transcriber(models[0].pathOrId, "nl").transcribe(str(wav), "meeting")
            self.assertIsInstance(segments, list)


if __name__ == "__main__":
    unittest.main()
