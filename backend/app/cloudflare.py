"""Speech to text, answers and storage from Cloudflare, only within its free use."""

import base64
import json
import math
import re
import urllib.error
import urllib.request

from .audio import SAMPLE_RATE, pcm, wav
from .state import Budget, OutOfQuota, stop_if_cancelled

API = "https://api.cloudflare.com/client/v4/accounts"
WHISPER = "@cf/openai/whisper-large-v3-turbo"
GEMMA = "@cf/google/gemma-4-26b-a4b-it"
# Prices in neurons, from the pages of the two models on 2026-12-31.
PER_AUDIO_MINUTE = 46.63
PER_TOKEN_IN, PER_TOKEN_OUT = 9_091 / 1e6, 27_273 / 1e6
MAX_TOKENS_OUT = 120
# What the model adds around each message, generously.
TOKENS_PER_MESSAGE = 16
HEAR_SECONDS, THINK_SECONDS, STORE_SECONDS = 10, 12, 5
MAX_REPLY_BYTES = 1_000_000
# "You have used up your daily free allocation": the documented code, and an older one.
NOTHING_LEFT = {3036, 4006}


class _NoRedirect(urllib.request.HTTPRedirectHandler):
    """A redirect would carry the key and the voice to another address."""

    def redirect_request(self, *_args):
        return None


def no_redirect() -> urllib.request.OpenerDirector:
    """Opens exactly the address that it gets, also without a proxy."""
    return urllib.request.build_opener(urllib.request.ProxyHandler({}), _NoRedirect)


class Api:
    def __init__(self, account: str, token: str, api: str = API) -> None:
        if not re.fullmatch(r"[0-9a-f]{32}", account):
            raise RuntimeError("CLOUDFLARE_ACCOUNT_ID must be 32 hexadecimal digits")
        if not re.fullmatch(r"[!-~]{20,200}", token):
            raise RuntimeError("CLOUDFLARE_API_TOKEN is missing or has a wrong form")
        self.url, self.token = f"{api}/{account}", token
        self.opener = no_redirect()

    def post(self, path: str, body: dict, seconds: float) -> dict:
        request = urllib.request.Request(
            f"{self.url}/{path}",
            json.dumps(body).encode(),
            {"Content-Type": "application/json", "Authorization": f"Bearer {self.token}"},
        )
        with self.opener.open(request, timeout=seconds) as response:
            return json.loads(response.read(MAX_REPLY_BYTES))


class WorkersAi:
    def __init__(self, api: Api, neurons: Budget) -> None:
        self.api, self.neurons = api, neurons

    def _run(self, path: str, body: dict, seconds: float) -> dict:
        # To count can take a while.
        stop_if_cancelled()
        try:
            return self.api.post(path, body, seconds)
        except urllib.error.HTTPError as error:
            if _says_nothing_left(error):
                self.neurons.exhaust()
                raise OutOfQuota("neurons") from None
            raise

    def hear(self, samples) -> str:
        # Every started second counts as a whole one.
        seconds = math.ceil(len(samples) / SAMPLE_RATE)
        self.neurons.reserve(seconds / 60 * PER_AUDIO_MINUTE)
        sound = base64.b64encode(wav(pcm(samples))).decode()
        body = {"audio": sound, "language": "en", "vad_filter": True}
        return self._run(f"ai/run/{WHISPER}", body, HEAR_SECONDS)["result"]["text"].strip()

    def think(self, messages: list[dict]) -> tuple[str, bool]:
        # A token is at least one byte, so this is more than it can be.
        size = sum(len(m["content"].encode()) + TOKENS_PER_MESSAGE for m in messages)
        worst = size * PER_TOKEN_IN + MAX_TOKENS_OUT * PER_TOKEN_OUT
        period = self.neurons.reserve(worst)
        body = {
            "model": GEMMA,
            "messages": messages,
            "max_completion_tokens": MAX_TOKENS_OUT,
            "temperature": 0.4,
            "chat_template_kwargs": {"enable_thinking": False},
        }
        answer = self._run("ai/v1/chat/completions", body, THINK_SECONDS)
        choice = answer["choices"][0]
        usage = answer.get("usage") or {}
        tokens = usage.get("prompt_tokens"), usage.get("completion_tokens")
        # Without a believable number the worst case stays. More than that counts too.
        if all(type(count) is int and count > 0 for count in tokens):
            used = tokens[0] * PER_TOKEN_IN + tokens[1] * PER_TOKEN_OUT
            self.neurons.settle(period, worst - used)
        return choice["message"]["content"] or "", choice.get("finish_reason") == "length"


def _says_nothing_left(error: urllib.error.HTTPError) -> bool:
    try:
        errors = json.loads(error.read(10_000))["errors"]
        return any(item.get("code") in NOTHING_LEFT for item in errors)
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        return False


class D1Store:
    """Keeps everything in a small database, also when the server itself is gone.

    Only the deployment creates the tables (deploy/tables.sql). If they are lost, nobody
    knows what was used, and then nothing may be used.
    """

    # Values arrive as text, and text is always more than a number. Hence the casts.
    TAKE = (
        "INSERT INTO ledger SELECT ?1, ?2, CAST(?3 AS REAL)"
        " WHERE CAST(?3 AS REAL) <= CAST(?4 AS REAL)"
        " ON CONFLICT DO UPDATE SET used = used + excluded.used"
        " WHERE used + excluded.used <= CAST(?4 AS REAL) RETURNING used"
    )

    def __init__(self, api: Api, database: str) -> None:
        if not re.fullmatch(r"[0-9a-f-]{36}", database):
            raise RuntimeError("BMO_D1 must be the ID of a D1 database")
        self.api, self.path = api, f"d1/database/{database}/query"

    def _run(self, sql: str, *values) -> list[dict]:
        body = {"sql": sql, "params": [str(value) for value in values]}
        answer = self.api.post(self.path, body, STORE_SECONDS)["result"][0]
        if answer["success"] is not True:
            raise OSError("the database failed")
        return answer["results"]

    def take(self, service: str, period: str, amount: float, most: float) -> bool:
        return len(self._run(self.TAKE, service, period, amount, most)) == 1

    def save(self, data: bytes) -> None:
        self._run("INSERT OR REPLACE INTO talk VALUES (1, ?1)", data.decode("ascii"))

    def load(self) -> bytes | None:
        rows = self._run("SELECT data FROM talk WHERE id = 1")
        return rows[0]["data"].encode("ascii") if rows else None

    def clear(self) -> None:
        self._run("DELETE FROM talk")
