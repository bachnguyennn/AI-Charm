import asyncio
import socket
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
from app.audio import MAX_SAMPLES, is_voice_wav, pcm, voice_in
from app.main import _AiTurns, create_app
from tests.test_voice_v2 import SECRET, headers, make_wav, plain_server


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
        turn, *sounds = self.companion.answer(bytes(320), threading.Event())
        self.companion.remember(turn)
        turn.samples = sum(map(len, sounds))
        return turn


async def whole(turns, device):
    """A turn as the server runs it, up to the last sentence."""
    async with turns.turn(device, bytes(320)) as next_part:
        turn = await next_part()
        while await next_part() is not None:
            pass
    turns.ai.remember(turn)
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
    assert turn.samples == 100 and fake.said == ["Forty-two."]
    fake.turn("Double that.")
    assert fake.asked[1] == ["What is 17 plus 25?", "Forty-two.", "Double that."]
    assert fake.companion.timer.interval == MEMORY_SECONDS
    fake.companion.timer.function()  # too early, as if the timer before was late
    assert len(fake.companion.talk) == 4
    fake.companion.talk_ends = 0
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
    assert fake.turn("Stop.").samples == 0
    assert fake.asked == []


def test_a_long_answer_ends_after_a_whole_sentence():
    fake = Fake(answer="One. Two. Three.", samples=MAX_SAMPLES // 2)
    assert fake.turn().samples == MAX_SAMPLES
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
    assert pcm(np.array([2.0, -2.0])) == b"\xff\x7f\x01\x80"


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
        list(fake.companion.answer(bytes(320), cancelled))
    assert fake.said == [] and fake.companion.talk == []

    fake, cancelled = Fake(), threading.Event()
    fake.companion.say = lambda text: cancelled.set() or np.zeros(1, np.float32)
    with pytest.raises(AiError):
        list(fake.companion.answer(bytes(320), cancelled))
    assert fake.companion.talk == []


def test_a_cancelled_command_does_nothing():
    fake, cancelled = Fake(), threading.Event()
    fake.turn()
    fake.companion.hear = lambda sound: cancelled.set() or "Forget our talk."
    with pytest.raises(AiError):
        list(fake.companion.answer(bytes(320), cancelled))
    assert len(fake.companion.talk) == 2


def test_a_talk_that_ends_during_an_answer_does_not_come_back():
    fake = Fake()
    fake.turn()

    def think(messages):
        fake.companion.talk_ends = 0
        return "Eighty-four.", False

    fake.companion.think = think
    fake.turn("Double that.")
    assert [message["content"] for message in fake.companion.talk] == [
        "Double that.",
        "Eighty-four.",
    ]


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
        gone = asyncio.ensure_future(whole(turns, first))
        await asyncio.sleep(0.1)
        first.left.set()
        with pytest.raises(HTTPException):
            await gone
        following = asyncio.ensure_future(whole(turns, Device()))
        await asyncio.sleep(0.1)
        assert not following.done() and len(running) == 1
        assert fake.said == []
        go.set()
        assert (await following).action == "none"
        assert len(fake.companion.talk) == 2 and fake.said == ["Forty-two."]
        # Somebody who already left is not even listened to.
        fake.companion.hear = None
        with pytest.raises(HTTPException):
            await whole(turns, Device(has_left=True))
        assert len(fake.companion.talk) == 2 and turns.work is None

    asyncio.run(check())


def test_only_the_sound_is_heard():
    plain = make_wav(1)
    junk = struct.pack("<4sI", b"JUNK", 12) + b"data" + bytes(8)
    sneaky = b"RIFF" + struct.pack("<I", len(plain) + 12) + b"WAVE" + junk + plain[12:]
    assert voice_in(sneaky) == bytes(2)


def test_libraries_cannot_print_what_was_said():
    code = (
        "import os, sys; from app.ai import silence_native_logs as f; f(); f();"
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


def sentences_in(body):
    """What the device hears, and whether the reply is complete."""
    sizes, at = [], 0
    while at < len(body):
        size = struct.unpack_from("<I", body, at)[0]
        at += 4 + size * 2
        if size == 0:
            return sizes, at == len(body)
        sizes.append(size)
    return sizes, False


def test_every_sentence_is_sent_on_its_own():
    fake = Fake(answer="Forty-two. That was easy!")
    client = TestClient(create_app(device_secret=SECRET, ai=fake.companion))

    def ask(number):
        return client.post(
            "/api/v3/voice", content=make_wav(), headers=headers(f"turn-{number}")
        )

    response = ask(1)
    assert response.status_code == 200 and "content-length" not in response.headers
    assert response.headers["content-type"] == "application/vnd.bmo.sentences"
    assert response.headers["x-request-id"] == "turn-1"
    assert sentences_in(response.content) == ([100, 100], True)
    assert len(fake.companion.talk) == 2
    fake.heard = "Stop."
    assert sentences_in(ask(2).content) == ([], True)

    # An error in the second sentence comes too late for a status: there is no end.
    fake.heard = "What is 17 plus 25?"
    good = fake.companion.say
    fake.companion.say = lambda text: good(text) if text == "Forty-two." else None
    assert sentences_in(ask(3).content) == ([100], False)
    assert len(fake.companion.talk) == 2
    fake.companion.say = lambda text: None
    assert ask(4).status_code == 503
    fake.companion.say = good
    assert sentences_in(ask(5).content) == ([100, 100], True)


def test_the_first_sentence_does_not_wait_for_the_second():
    async def check():
        fake, go = Fake(answer="One. Two."), threading.Event()
        good = fake.companion.say

        def say(text):
            if text == "Two.":
                go.wait(5)
            return good(text)

        fake.companion.say = say
        async with _AiTurns(fake.companion).turn(Device(), bytes(320)) as next_part:
            await next_part()
            assert len(await next_part()) == 100 and not go.is_set()
            go.set()
            assert len(await next_part()) == 100 and await next_part() is None

    asyncio.run(check())


def test_a_device_that_stops_reading_does_not_block_the_next(monkeypatch):
    monkeypatch.setattr("app.main.REPLY_SECONDS", 0.2)
    app = create_app(device_secret=SECRET, ai=Fake().companion)
    names = [(k.lower().encode(), v.encode()) for k, v in headers().items()]
    body = make_wav()
    names.append((b"content-length", str(len(body)).encode()))
    scope = {"type": "http", "method": "POST", "path": "/api/v3/voice", "headers": names}
    scope |= {"query_string": b"", "http_version": "1.1", "scheme": "http"}

    async def check():
        parts = [{"type": "http.request", "body": body}]

        async def receive():
            return parts.pop() if parts else await asyncio.Event().wait()

        async def send(message):
            if message["type"] == "http.response.body":
                await asyncio.Event().wait()

        await asyncio.wait_for(app(scope, receive, send), 3)

    asyncio.run(check())
    client = TestClient(app)
    response = client.post("/api/v3/voice", content=body, headers=headers("turn-2"))
    assert sentences_in(response.content) == ([100], True)


def test_leaving_between_two_sentences_stops_the_second():
    async def check():
        fake, device = Fake(answer="One. Two. Three."), Device()
        good, has_begun = fake.companion.say, threading.Event()

        def say(text):
            if text == "Two.":
                has_begun.set()
                time.sleep(0.2)
            return good(text)

        fake.companion.say = say
        turns = _AiTurns(fake.companion)
        with pytest.raises(HTTPException):
            async with turns.turn(device, bytes(320)) as next_part:
                await next_part()
                await next_part()
                await asyncio.to_thread(has_begun.wait, 5)
                device.left.set()
                await next_part()
        await turns.work
        assert fake.said == ["One.", "Two."] and fake.companion.talk == []

    asyncio.run(check())


def test_a_closed_server_refuses_everything():
    client = TestClient(
        create_app(device_secret=SECRET, ai=Fake().companion, is_open=lambda: False)
    )
    assert client.get("/api/v2/health", headers=headers()).status_code == 503
    for version in ("v2", "v3"):
        response = client.post(f"/api/{version}/voice", content=make_wav(), headers=headers())
        assert response.status_code == 503


def test_the_mock_streams_too_and_can_break_off():
    for fault, expected in (("", True), ("truncate", False)):
        client = TestClient(create_app(device_secret=SECRET, mock_fault=fault))
        response = client.post("/api/v3/voice", content=make_wav(), headers=headers())
        sizes, is_complete = sentences_in(response.content)
        assert is_complete is expected and len(sizes) == (2 if expected else 1)
        assert response.headers["x-reply-source"] == "mock"
    assert client.post("/api/v3/voice", content=make_wav()).status_code == 401
    production = create_app(device_secret=SECRET, environment="production")
    assert TestClient(production).get("/openapi.json").status_code == 404


def test_sound_can_arrive_while_somebody_speaks():
    fake, heard = Fake(), []
    hear = fake.companion.hear
    fake.companion.hear = lambda sound: heard.append(len(sound)) or hear(sound)
    client = TestClient(create_app(device_secret=SECRET, ai=fake.companion))

    def ask(pieces, number, version="v3"):
        about = {**headers(f"turn-{number}"), "Content-Type": "audio/pcm"}
        url = f"/api/{version}/voice"
        return client.post(url, content=iter(pieces), headers=about).status_code

    # The pieces may end in the middle of a sample, but not the whole.
    assert ask([b"\1" * 1023, b"\1" * 1025], 1) == 200
    assert heard == [1024]
    assert ask([b"\1" * 1023], 2) == 400
    assert ask([], 3) == 400
    assert ask([bytes(MAX_SAMPLES), bytes(MAX_SAMPLES), bytes(2)], 4) == 413
    assert ask([bytes(MAX_SAMPLES)] * 3, 5) == 413
    assert ask([bytes(1024)], 6, "v2") == 415
    assert heard == [1024]


def test_the_server_can_close_while_somebody_speaks():
    fake, is_open = Fake(), [True]
    app = create_app(
        device_secret=SECRET, ai=fake.companion, is_open=lambda: is_open[0]
    )

    def speak():
        yield bytes(1024)
        is_open[0] = False
        yield bytes(1024)

    about = {**headers(), "Content-Type": "audio/pcm"}
    response = TestClient(app).post("/api/v3/voice", content=speak(), headers=about)
    assert response.status_code == 503 and not fake.asked


def test_half_a_question_is_never_answered():
    fake = Fake()
    with plain_server(ai=fake.companion) as port:
        about = {**headers(), "Content-Type": "audio/pcm", "Transfer-Encoding": "chunked"}
        head = "POST /api/v3/voice HTTP/1.1\r\nHost: bmo\r\n"
        head += "".join(f"{name}: {value}\r\n" for name, value in about.items())
        with socket.create_connection(("127.0.0.1", port)) as device:
            device.sendall(head.encode() + b"\r\n400\r\n" + bytes(1024) + b"\r\n")
            time.sleep(0.2)
        # A network that is gone says nothing, so the first try still seems to send.
        with socket.create_connection(("127.0.0.1", port)) as gone:
            gone.sendall(head.encode() + b"\r\n400\r\n" + bytes(1024) + b"\r\n")
            time.sleep(0.1)
            assert not fake.said
            text = head.replace(about["X-Request-ID"], "turn-2")
            with socket.create_connection(("127.0.0.1", port)) as device:
                device.sendall(text.encode() + b"\r\n2\r\n\0\0\r\n0\r\n\r\n")
                assert b" 200 " in device.recv(100)
