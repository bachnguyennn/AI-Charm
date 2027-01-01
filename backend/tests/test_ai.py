import asyncio
import struct
import subprocess
import sys
import threading
import time
from pathlib import Path

import numpy as np
import pytest
from fastapi import HTTPException
from fastapi.testclient import TestClient

from app.ai import (
    MEMORY_SECONDS,
    NOT_HEARD,
    TOO_LONG,
    AiError,
    Companion,
    command_in,
    in_character,
    sentences_of,
    spoken_time,
    to_device_rate,
)
from app.audio import MAX_SAMPLES, is_voice_wav, voice_in, wav
from app.main import _AiTurns, create_app
from tests.test_voice_v2 import SECRET, headers, make_wav


class Fake:
    """Stands in for the three models and remembers what they were asked."""

    def __init__(self, heard="What is 17 plus 25?", answer="Forty-two.", samples=100):
        self.heard, self.reply, self.samples = heard, (answer, False), samples
        self.asked, self.said = [], []
        self.companion = Companion(self.hear, self.think, self.say)

    def hear(self, samples):
        return self.heard

    def think(self, messages):
        self.asked.append([message["content"] for message in messages[1:]])
        return self.reply

    def say(self, text):
        self.said.append(text)
        samples = 100 if text == TOO_LONG else self.samples
        return np.full(samples, 0.5, np.float32)

    def turn(self, heard=None):
        self.heard = self.heard if heard is None else heard
        turn = self.companion.answer(bytes(320), threading.Event())
        self.companion.remember(turn)
        return turn


@pytest.mark.parametrize(
    ("text", "action"),
    [
        ("Show my website.", "show_qr"),
        ("Hey BMO, can you please show me your QR code?", "show_qr"),
        ("What's the time?", "tell_time"),
        ("Can you dance for me?", "dance"),
        ("Go to sleep now, Bemo.", "sleep"),
        ("Never mind.", "return_idle"),
        ("Read my email", "none"),
        ("I had a hard time at work", "none"),
        ("Why do we sleep?", "none"),
        ("Don't go to sleep.", "none"),
        ("What is home automation?", "none"),
        ("Что значит sleep?", "none"),
        ("", "none"),
    ],
)
def test_only_a_whole_sentence_is_a_command(text, action):
    assert command_in(text) == action


def test_answers_and_follow_up_until_the_talk_is_forgotten():
    fake = Fake()
    turn = fake.turn()
    assert (turn.action, turn.emotion) == ("none", "neutral")
    assert is_voice_wav(turn.sound) and fake.said == ["Forty-two."]
    fake.turn("Double that.")
    assert fake.asked[1] == ["What is 17 plus 25?", "Forty-two.", "Double that."]
    assert fake.companion.timer.interval == MEMORY_SECONDS
    fake.companion.timer.function()
    assert fake.companion.talk == []
    fake.turn("Double that.")
    assert fake.asked[2] == ["Double that."]
    for _ in range(20):
        fake.turn("And now?")
    assert len(fake.asked[-1]) == 9


def test_commands_and_silence_do_not_ask_the_model():
    fake = Fake()
    assert fake.turn("Show my website").action == "show_qr"
    assert fake.turn("").action == "none"
    assert fake.said[-1] == NOT_HEARD
    assert len(fake.turn("Stop.").sound) == 44
    assert fake.asked == []


def test_a_long_answer_ends_after_a_whole_sentence():
    fake = Fake(answer="One. Two. Three.", samples=MAX_SAMPLES // 2)
    assert len(fake.turn().sound) == 44 + MAX_SAMPLES * 2
    assert fake.companion.talk[-1]["content"] == "One. Two."
    fake = Fake(samples=MAX_SAMPLES + 5)
    fake.turn()
    assert fake.said == ["Forty-two.", TOO_LONG]
    fake = Fake()
    fake.reply = ("A sentence without an", True)
    fake.turn()
    assert fake.said == [TOO_LONG]


def test_text_sound_and_time():
    assert sentences_of("**Hi** Boss.\n\nIt is") == ["Hi Boss.", "It is"]
    assert sentences_of("Hi Boss. It is", is_cut=True) == ["Hi Boss."]
    assert sentences_of("Hi Boss.", is_cut=True) == ["Hi Boss."]
    assert sentences_of(" ") == [] and sentences_of("Hi. 🙂") == ["Hi."]
    clock = lambda hour, minute: time.struct_time((2026, 1, 1, hour, minute, 0, 0, 1, 0))
    assert spoken_time(clock(0, 5)) == "It's 12:05 AM."
    assert spoken_time(clock(15, 0)) == "It's 3 o'clock."
    tone = np.sin(2 * np.pi * 440 * np.arange(24_000) / 24_000)
    expected = np.sin(2 * np.pi * 440 * np.arange(16_000) / 16_000)
    assert np.abs(to_device_rate(tone, 24_000) - expected).max() < 0.01
    # Louder than possible must not wrap around into noise.
    assert wav(np.array([2.0, -2.0]))[44:] == b"\xff\x7f\x01\x80"


def test_all_voices_are_equally_loud_and_never_too_loud():
    tone = np.sin(2 * np.pi * 440 * np.arange(16_000) / 16_000).astype(np.float32)
    for level in (0.01, 1.0):
        for buzz in (0.0, 0.7):
            sound = in_character(tone * level, buzz)
            assert abs(np.sqrt(np.mean(sound**2)) - 0.09) < 0.001
    click = np.zeros(1_000, np.float32)
    click[5] = 1
    assert np.abs(in_character(click, 0.7)).max() <= 0.7001
    assert not in_character(np.zeros(10, np.float32), 0.7).any()


def test_a_failure_says_nothing_and_logs_no_words(capsys):
    fake = Fake(heard="my secret plan")

    def broken(messages):
        raise OSError(f"cannot send {messages}")

    fake.companion.think = broken
    with pytest.raises(AiError):
        fake.turn()
    assert fake.said == [] and fake.companion.talk == []
    output = "".join(capsys.readouterr())
    assert "OSError" in output and "secret" not in output


def test_a_cancelled_turn_stops_and_is_forgotten():
    fake, cancelled = Fake(), threading.Event()

    def think(messages):
        cancelled.set()
        return "Forty-two.", False

    fake.companion.think = think
    with pytest.raises(AiError):
        fake.companion.answer(bytes(320), cancelled)
    assert fake.said == [] and fake.companion.talk == []

    fake, cancelled = Fake(), threading.Event()
    fake.companion.say = lambda text: cancelled.set() or np.zeros(1, np.float32)
    with pytest.raises(AiError):
        fake.companion.answer(bytes(320), cancelled)
    assert fake.companion.talk == []


class Device:
    """Stands in for a request whose device leaves when told."""

    def __init__(self, has_left=False):
        self.left = asyncio.Event()
        if has_left:
            self.left.set()

    async def receive(self):
        await self.left.wait()
        return {"type": "http.disconnect"}


def test_leaving_counts_and_the_next_turn_waits_for_the_old_one():
    async def check():
        fake, go, running = Fake(), threading.Event(), []

        def think(messages):
            running.append(1)
            assert len(running) == 1
            go.wait(5)
            running.pop()
            return "Forty-two.", False

        fake.companion.think = think
        turns, first = _AiTurns(fake.companion), Device()
        gone = asyncio.ensure_future(turns.run(first, bytes(320)))
        await asyncio.sleep(0.1)
        first.left.set()
        with pytest.raises(HTTPException):
            await gone
        following = asyncio.ensure_future(turns.run(Device(), bytes(320)))
        await asyncio.sleep(0.1)
        assert not following.done() and len(running) == 1
        assert fake.said == []
        go.set()
        assert (await following).action == "none"
        assert len(fake.companion.talk) == 2 and fake.said == ["Forty-two."]
        # Somebody who already left is not even listened to.
        fake.companion.hear = None
        with pytest.raises(HTTPException):
            await turns.run(Device(has_left=True), bytes(320))
        assert len(fake.companion.talk) == 2 and turns.work is None

    asyncio.run(check())


def test_only_the_sound_is_heard():
    plain = make_wav(1)
    junk = struct.pack("<4sI", b"JUNK", 12) + b"data" + bytes(8)
    sneaky = b"RIFF" + struct.pack("<I", len(plain) + 12) + b"WAVE" + junk + plain[12:]
    assert voice_in(sneaky) == bytes(2)


def test_libraries_cannot_print_what_was_said():
    code = (
        "import os, sys; from app.ai import silence_native_logs as f; f();"
        "os.write(2, b'secret'); print('kept', file=sys.stderr)"
    )
    done = subprocess.run(
        [sys.executable, "-B", "-c", code], capture_output=True, cwd=Path(__file__).parent.parent
    )
    assert done.returncode == 0 and done.stderr.strip() == b"kept"


def test_the_api_marks_real_answers():
    fake = Fake()
    client = TestClient(create_app(device_secret=SECRET, ai=fake.companion))
    assert client.get("/health").json() == {"status": "ok", "mode": "ai"}
    response = client.post("/api/v2/voice", content=make_wav(), headers=headers())
    assert response.status_code == 200 and is_voice_wav(response.content)
    assert response.headers["x-reply-source"] == "ai"
    assert response.headers["x-action"] == "none"

    def broken(messages):
        raise OSError

    fake.companion.think = broken
    response = client.post("/api/v2/voice", content=make_wav(), headers=headers("turn-2"))
    assert response.status_code == 503


def test_faults_work_only_with_the_mock():
    with pytest.raises(RuntimeError):
        create_app(device_secret=SECRET, ai=Fake().companion, mock_fault="slow")
