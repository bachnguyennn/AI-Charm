"""Stands in for Cloudflare on this computer, so that tests need no account.

It knows only the formats in Cloudflare's documentation. Run it alone to measure:
`python -m tests.fake_cloudflare 8555 0.6 0.7` waits like a slow network would.
"""

import base64
import json
import sqlite3
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

from app.audio import voice_in

TABLES = Path(__file__).parent.parent / "deploy" / "tables.sql"
ACCOUNT, TOKEN, DATABASE = "a" * 32, "t" * 40, "d" * 36
HEARD = "Why is the sky blue?"
ANSWER = (
    "It's all about light, Boss. Blue light is scattered around by the air much more "
    "than red light, so it reaches you from everywhere."
)


class FakeCloudflare(ThreadingHTTPServer):
    daemon_threads = True

    def __init__(self, port: int = 0, hear_seconds=0.0, think_seconds=0.0) -> None:
        super().__init__(("127.0.0.1", port), _Handler)
        self.hear_seconds, self.think_seconds = hear_seconds, think_seconds
        self.heard, self.answer, self.finish = HEARD, ANSWER, "stop"
        self.usage = {"prompt_tokens": 300, "completion_tokens": 30}
        # Status and body instead of an answer, for the parts whose path has this text.
        self.failures: dict[str, tuple[int, dict]] = {}
        self.calls: list[tuple[str, dict]] = []
        self.database = sqlite3.connect(":memory:", check_same_thread=False)
        self.database.executescript(TABLES.read_text())
        self.lock = threading.Lock()
        self.api = f"http://127.0.0.1:{self.server_address[1]}"

    def __enter__(self):
        threading.Thread(target=self.serve_forever, daemon=True).start()
        return self

    def __exit__(self, *_):
        self.shutdown()
        self.server_close()

    def paths(self) -> list[str]:
        return [path for path, _ in self.calls]

    def reply(self, path: str, body: dict) -> dict:
        if path == f"d1/database/{DATABASE}/query":
            assert all(isinstance(value, str) for value in body["params"])
            with self.lock, self.database:
                cursor = self.database.execute(body["sql"], body["params"])
                names = [column[0] for column in cursor.description or ()]
                rows = [dict(zip(names, row)) for row in cursor.fetchall()]
            return {"result": [{"results": rows, "success": True}], "success": True}
        if path == "ai/run/@cf/openai/whisper-large-v3-turbo":
            assert voice_in(base64.b64decode(body["audio"], validate=True))
            time.sleep(self.hear_seconds)
            return {"result": {"text": f" {self.heard}"}, "success": True}
        assert path == "ai/v1/chat/completions"
        assert body["model"] == "@cf/google/gemma-4-26b-a4b-it"
        assert body["chat_template_kwargs"] == {"enable_thinking": False}
        time.sleep(self.think_seconds)
        message = {"role": "assistant", "content": self.answer}
        choice = {"index": 0, "message": message, "finish_reason": self.finish}
        return {"choices": [choice], "usage": self.usage}


class _Handler(BaseHTTPRequestHandler):
    def do_POST(self) -> None:
        server = self.server
        body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        path = self.path.removeprefix(f"/{ACCOUNT}/")
        server.calls.append((path, body))
        failure = next((f for part, f in server.failures.items() if part in path), None)
        if self.headers["Authorization"] != f"Bearer {TOKEN}":
            failure = 401, {"errors": [{"code": 10000}]}
        status, answer = failure or (200, server.reply(path, body))
        data = json.dumps(answer).encode()
        self.send_response(status)
        if status == 302:
            self.send_header("Location", f"{server.api}/elsewhere")
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *_args) -> None:
        pass


if __name__ == "__main__":
    port, hear, think = sys.argv[1:]
    FakeCloudflare(int(port), float(hear), float(think)).serve_forever()
