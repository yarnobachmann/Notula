import io
import json
import unittest

from meeting_assistant.worker import run


class WorkerTests(unittest.TestCase):
    def test_unknown_command_returns_json_error(self):
        output = io.StringIO()
        import contextlib
        with contextlib.redirect_stdout(output):
            run(io.StringIO('{"type":"bad"}\n'))
        result = json.loads(output.getvalue())
        self.assertEqual(result["type"], "error")


if __name__ == "__main__":
    unittest.main()
