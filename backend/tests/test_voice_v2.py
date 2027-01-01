import asyncio
import http.client
import io
import os
import socket
import ssl
import struct
import subprocess
import sys
import threading
import time
import wave
from contextlib import contextmanager
from pathlib import Path

import pytest
import uvicorn
from fastapi.testclient import TestClient

from app import main
from app.audio import MAX_WAV_BYTES, melody, wav
from app.intents import ACTION_ALLOWLIST
from app.main import create_app

BACKEND = Path(__file__).parent.parent
SECRET = "test-device-secret-0123456789-abcdef"
VOICE = "/api/v2/voice"


@pytest.fixture(autouse=True)
def clean_environment(monkeypatch):
    for name in ("APP_ENV", "DEVICE_SECRET", "MOCK_SENTENCES", "MOCK_FAULT"):
        monkeypatch.delenv(name, raising=False)


def make_client(**options):
    return TestClient(create_app(**{"device_secret": SECRET, **options}))


def make_wav(samples=160, *, rate=16_000, channels=1, width=2):
    output = io.BytesIO()
    with wave.open(output, "wb") as wav:
        wav.setnchannels(channels)
        wav.setsampwidth(width)
        wav.setframerate(rate)
        wav.writeframes(bytes(samples * channels * width))
    return output.getvalue()


def headers(request_id="turn-1", **changes):
    result = {
        "Content-Type": "audio/wav",
        "X-Device-Secret": SECRET,
        "X-Request-ID": request_id,
    }
    for name, value in changes.items():
        name = name.replace("_", "-")
        if value is None:
            del result[name]
        else:
            result[name] = value
    return result


def post(client, body=None, request_id="turn-1", **changes):
    return client.post(
        VOICE,
        content=make_wav() if body is None else body,
        headers=headers(request_id, **changes),
    )


def test_turns_walk_through_the_sentences_and_wrap_around():
    client = make_client()
    expected = [
        ("none", "neutral"),
        ("show_qr", "happy"),
        ("sleep", "neutral"),
        ("none", "neutral"),
    ]
    for turn, (action, emotion) in enumerate(expected):
        # A refused request must not move the list forward.
        assert post(client, b"not a wav").status_code == 400
        response = post(client, request_id=f"turn-{turn}")
        assert response.status_code == 200
        assert response.headers["content-type"] == "audio/wav"
        assert response.headers["content-length"] == str(len(response.content))
        assert response.headers["x-request-id"] == f"turn-{turn}"
        assert response.headers["x-action"] == action
        assert response.headers["x-emotion"] == emotion
        assert response.headers["x-expires-in"] == "30"
        assert response.headers["x-reply-source"] == "mock"


def test_every_action_has_its_own_short_quiet_melody():
    sentences = {
        "none": "hello",
        "show_qr": "portfolio",
        "return_idle": "cancel",
        "tell_time": "what time is it",
        "dance": "dance",
        "sleep": "go to sleep",
        "wake": "wake up",
    }
    assert sentences.keys() == ACTION_ALLOWLIST
    client = make_client(mock_sentences=list(sentences.values()))
    sounds = set()
    for turn, action in enumerate(sentences):
        response = post(client, request_id=str(turn))
        assert response.headers["x-action"] == action
        sounds.add(response.content)
        with wave.open(io.BytesIO(response.content)) as wav:
            assert wav.getparams()[:3] == (1, 2, 16_000)
            count = wav.getnframes()
            samples = struct.unpack(f"<{count}h", wav.readframes(count))
        assert 0.8 <= count / 16_000 <= 2
        assert 8000 <= max(map(abs, samples)) <= 8250
        assert samples[0] == samples[-1] == 0
        # The steepest allowed step is that of a full 1,047 Hz sine.
        assert max(abs(b - a) for a, b in zip(samples, samples[1:])) < 3500
    assert len(sounds) == len(sentences)


def test_sentences_from_the_environment(monkeypatch):
    monkeypatch.setenv("MOCK_SENTENCES", " dance ; wake up ;")
    client = make_client()
    actions = [post(client, request_id=str(i)).headers["x-action"] for i in range(3)]
    assert actions == ["dance", "wake", "dance"]


def test_health():
    client = make_client()
    body = {"status": "ok", "mode": "mock"}
    assert client.get("/health").json() == body
    assert client.get("/api/v2/health").status_code == 401
    response = client.get("/api/v2/health", headers={"X-Device-Secret": SECRET})
    assert response.status_code == 200
    assert response.json() == body


@pytest.mark.parametrize("environment", ["development", "production"])
def test_credential(environment):
    client = make_client(environment=environment)
    assert post(client, X_Device_Secret=None).status_code == 401
    assert post(client, X_Device_Secret="").status_code == 401
    assert post(client, X_Device_Secret=SECRET[:-1] + "x").status_code == 401
    assert post(client).status_code == 200


@pytest.mark.parametrize(
    "secret", [None, "", "s" * 31, "s" * 129, "s" * 32 + " ", "s" * 32 + "\n", "é" * 32]
)
def test_version_2_is_closed_without_a_proper_secret(secret):
    client = make_client(device_secret=secret)
    supplied = (secret or "").encode()
    for response in (
        post(client, X_Device_Secret=supplied),
        client.get("/api/v2/health", headers={"X-Device-Secret": supplied}),
        client.get("/api/v2/health"),
    ):
        assert response.status_code == 401
    # Version 1 stays open in development.
    assert client.post("/api/v1/chat", json={"message": "hi"}).status_code == 200


@pytest.mark.parametrize("secret", ["s" * 32, "~" * 128])
def test_secret_length_limits(secret):
    assert post(make_client(device_secret=secret), X_Device_Secret=secret).is_success


@pytest.mark.parametrize("value", [None, "audio/wave", "application/json", "audio/wav; a=b"])
def test_wrong_content_type(value):
    assert post(make_client(), Content_Type=value).status_code == 415


@pytest.mark.parametrize("value", ["", "a" * 65, "a_b", "a b", "a\n", "é".encode()])
def test_bad_request_id(value):
    assert post(make_client(), request_id=value).status_code == 400


def test_longest_request_id():
    assert post(make_client(), request_id="a" * 64).status_code == 200


def test_missing_and_bad_content_length():
    client = make_client()
    # An iterator makes the client send a chunked body without a length.
    assert post(client, iter([make_wav()])).status_code == 411
    assert post(client, Content_Length="-1").status_code == 400
    assert post(client, Content_Length="many").status_code == 400
    # Shorter and longer than the real body.
    assert post(client, Content_Length="100").status_code == 400
    assert post(client, Content_Length="1000").status_code == 400


def test_sizes():
    client = make_client()
    assert len(make_wav(240_000)) == MAX_WAV_BYTES == 480_044
    assert post(client, make_wav(240_000)).status_code == 200
    assert post(client, make_wav(240_001)).status_code == 413
    assert post(client, make_wav(240_001), Content_Length="100").status_code == 413


def edited(offset, new):
    wav = bytearray(make_wav())
    wav[offset : offset + len(new)] = new
    return bytes(wav)


@pytest.mark.parametrize(
    "body",
    {
        "nothing": b"",
        "text": b"hello" * 20,
        "no samples": make_wav(0),
        "rate": make_wav(rate=8_000),
        "stereo": make_wav(channels=2),
        "8 bit": make_wav(width=1),
        "24 bit": make_wav(width=3),
        "float": edited(20, b"\x03\x00"),
        "extensible": edited(20, b"\xfe\xff"),
        "byte rate": edited(28, b"\x01"),
        "RIFF size": edited(4, b"\xff\xff\xff\xff"),
        "big endian": edited(0, b"RIFX"),
        "data size too large": edited(40, struct.pack("<I", 322)),
        "data size too small": edited(40, struct.pack("<I", 318)),
        "truncated": make_wav()[:-2],
        "truncated, RIFF size fixed": edited(4, struct.pack("<I", 354))[:-2],
        "trailing garbage": make_wav() + b"xx",
        "trailing chunk": edited(4, struct.pack("<I", 364)) + b"LIST\0\0\0\0",
        "odd": edited(4, struct.pack("<I", 357) + b"WAVEfmt ")[:40]
        + struct.pack("<I", 321)
        + bytes(321),
        "no format": b"RIFF" + struct.pack("<I", 14) + b"WAVEdata\2\0\0\0ab",
    }.items(),
    ids=lambda item: item[0],
)
def test_bad_wav(body):
    assert post(make_client(), body[1]).status_code == 400


def test_extra_chunk_before_the_sound_is_valid():
    wav = make_wav()
    extra = b"LIST" + struct.pack("<I", 3) + b"abc\0"
    body = b"RIFF" + struct.pack("<I", len(wav) - 8 + len(extra)) + wav[8:36] + extra + wav[36:]
    assert post(make_client(), body).status_code == 200


def test_duplicate_id_and_malformed_request_does_not_use_it_up():
    client = make_client()
    assert post(client, b"not a wav").status_code == 400
    assert post(client, Content_Type="text/plain").status_code == 415
    assert post(client).status_code == 200
    assert post(client).status_code == 409
    # Only a bounded number of IDs is remembered.
    for turn in range(256):
        assert post(client, request_id=f"other-{turn}").status_code == 200
    assert post(client).status_code == 200


def test_errors_and_logs_do_not_repeat_request_data(caplog):
    caplog.set_level("DEBUG")
    client = make_client()
    responses = [
        post(client, request_id="private-id"),
        post(client, request_id="private-id"),
        post(client, b"private body", request_id="private-id"),
        post(client, request_id="private_id"),
        post(client, X_Device_Secret="private-secret"),
        post(client, Content_Type="private/type"),
    ]
    assert [r.status_code for r in responses] == [200, 409, 400, 400, 401, 415]
    for response in responses[1:]:
        assert response.json().keys() == {"detail"}
        assert "private" not in response.text
    assert "private" not in caplog.text
    assert SECRET not in caplog.text


def test_simple_faults():
    busy = post(make_client(mock_fault="busy"))
    assert (busy.status_code, busy.headers["retry-after"]) == (429, "1")
    assert post(make_client(mock_fault="down")).status_code == 503
    wrong_id = post(make_client(mock_fault="wrong_id"))
    assert wrong_id.status_code == 200
    assert wrong_id.headers["x-request-id"] != "turn-1"


def test_fault_settings(monkeypatch):
    with pytest.raises(RuntimeError, match="not a known fault"):
        make_client(mock_fault="unknown")
    monkeypatch.setenv("MOCK_FAULT", "busy")
    assert post(make_client()).status_code == 429
    with pytest.raises(RuntimeError, match="not allowed"):
        make_client(environment="production")


async def call_app(app, receive, content_length):
    """Send one request straight to the app and return its status."""
    sent = []

    async def send(message):
        sent.append(message)

    scope = {
        "type": "http",
        "asgi": {"version": "3.0"},
        "http_version": "1.1",
        "method": "POST",
        "scheme": "https",
        "path": VOICE,
        "raw_path": VOICE.encode(),
        "root_path": "",
        "query_string": b"",
        "headers": [
            (name.lower().encode(), value.encode())
            for name, value in headers(Content_Length=str(content_length)).items()
        ],
    }
    await app(scope, receive, send)
    return sent[0]["status"]


def test_reading_stops_above_the_limit():
    received = 0

    async def endless():
        nonlocal received
        received += 10_000
        return {"type": "http.request", "body": bytes(10_000), "more_body": True}

    status = asyncio.run(call_app(create_app(device_secret=SECRET), endless, 100))
    assert status == 413
    assert received <= MAX_WAV_BYTES + 10_000


def test_only_one_turn_at_a_time_and_a_stalled_upload_ends(monkeypatch):
    monkeypatch.setattr(main, "BODY_TIMEOUT_SECONDS", 0.2)

    async def stalled():
        await asyncio.sleep(60)

    async def finished():
        return {"type": "http.request", "body": make_wav(), "more_body": False}

    async def scenario():
        app = create_app(device_secret=SECRET)
        size = len(make_wav())
        first = asyncio.create_task(call_app(app, stalled, size))
        await asyncio.sleep(0.05)
        assert await call_app(app, finished, size) == 429
        assert await first == 400
        assert await call_app(app, finished, size) == 200

    asyncio.run(scenario())


def free_port():
    with socket.create_server(("127.0.0.1", 0)) as server:
        return server.getsockname()[1]


@contextmanager
def plain_server(**options):
    """Run the app in a real server, because only that has real connections."""
    port = free_port()
    app = create_app(device_secret=SECRET, **options)
    server = uvicorn.Server(
        uvicorn.Config(app, host="127.0.0.1", port=port, log_level="critical")
    )
    thread = threading.Thread(target=server.run)
    thread.start()
    try:
        deadline = time.monotonic() + 5
        while not server.started and time.monotonic() < deadline:
            time.sleep(0.01)
        assert server.started
        yield port
    finally:
        server.should_exit = True
        thread.join(5)


def start_turn(port, request_id):
    connection = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
    connection.request("POST", VOICE, make_wav(), headers(request_id))
    return connection


def test_disconnect_during_a_slow_reply_frees_the_turn():
    with plain_server(mock_fault="slow") as port:
        first = start_turn(port, "first")
        time.sleep(0.2)
        second = start_turn(port, "second")
        assert second.getresponse().status == 429
        first.close()
        time.sleep(0.2)
        third = start_turn(port, "third")
        third.sock.settimeout(0.3)
        # No quick 429 means that the third turn is now the one that waits.
        with pytest.raises(TimeoutError):
            third.getresponse()
        third.close()
        second.close()


def test_error_status_survives_a_long_upload():
    with plain_server() as port:
        for changes, status in (
            ({"X_Device_Secret": "wrong"}, 401),
            ({"X_Request_ID": "a_b"}, 400),
            ({"Content_Type": "text/plain"}, 415),
        ) * 5:
            connection = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
            connection.request(
                "POST", VOICE, make_wav(240_000), headers(Connection="close", **changes)
            )
            assert connection.getresponse().status == status
            connection.close()


def test_slow_reply_arrives_in_the_end(monkeypatch):
    monkeypatch.setattr(main, "SLOW_SECONDS", 0.05)
    assert post(make_client(mock_fault="slow")).status_code == 200


def test_truncated_reply_breaks_off():
    with plain_server(mock_fault="truncate") as port:
        connection = start_turn(port, "turn")
        response = connection.getresponse()
        assert response.headers["content-length"] == str(len(wav(melody("none"))))
        with pytest.raises(http.client.IncompleteRead) as error:
            response.read()
        assert len(error.value.partial) == len(wav(melody("none"))) // 2
        connection.close()


def run_dev_setup(folder, *options):
    return subprocess.run(
        [sys.executable, BACKEND / "dev_setup.py", "--dir", folder, *options],
        capture_output=True,
        text=True,
        timeout=15,
    )


def test_real_https_server(tmp_path):
    folder, other = tmp_path / "local", tmp_path / "other"
    for target in (folder, other):
        result = run_dev_setup(target)
        assert result.returncode == 0, result.stderr
    lines = (folder / "device.env").read_text().splitlines()
    secret = lines[2].removeprefix("BMO_DEVICE_SECRET=")
    assert lines == [
        "BMO_SERVER_NAME=bmo-dev.local",
        "BMO_SERVER_PORT=8443",
        f"BMO_DEVICE_SECRET={secret}",
        "BMO_CA_FILE=ca.der",
    ]
    assert len(secret) == 43

    before = {path.name: path.read_bytes() for path in folder.iterdir()}
    assert before.keys() == {
        "ca.pem", "ca.der", "server.pem", "server.key", "device.env"
    }
    refused = run_dev_setup(folder)
    assert refused.returncode != 0
    assert before == {path.name: path.read_bytes() for path in folder.iterdir()}
    replaced = run_dev_setup(other, "--force")
    assert replaced.returncode == 0
    for output in (result.stdout, refused.stderr, replaced.stdout):
        assert "BMO_DEVICE_SECRET" not in output

    port = free_port()
    log_path = tmp_path / "server.log"
    with log_path.open("wb") as log:
        server = subprocess.Popen(
            [
                sys.executable, BACKEND / "serve_local.py",
                "--dir", folder, "--host", "127.0.0.1", "--port", str(port),
            ],
            stdout=log,
            stderr=log,
            env={**os.environ, "PYTHONUNBUFFERED": "1"},
        )

    def connect(ca=folder / "ca.pem", name="bmo-dev.local", version=None):
        context = ssl.create_default_context(cafile=ca)
        context.verify_flags |= ssl.VERIFY_X509_STRICT
        if version:
            context.minimum_version = context.maximum_version = version
        plain = socket.create_connection(("127.0.0.1", port), timeout=5)
        try:
            return context.wrap_socket(plain, server_hostname=name)
        except BaseException:
            plain.close()
            raise

    try:
        deadline = time.monotonic() + 15
        while True:
            assert server.poll() is None, log_path.read_text()
            try:
                socket.create_connection(("127.0.0.1", port), timeout=1).close()
                break
            except OSError:
                assert time.monotonic() < deadline, "the server did not start"
                time.sleep(0.05)

        for version in (ssl.TLSVersion.TLSv1_2, ssl.TLSVersion.TLSv1_3):
            connection = http.client.HTTPConnection("bmo-dev.local", port)
            connection.sock = connect(version=version)
            request_headers = headers(
                version.name.replace("_", "-"),
                X_Device_Secret=secret,
                Connection="close",
            )
            connection.request("POST", VOICE, make_wav(), request_headers)
            response = connection.getresponse()
            assert response.status == 200
            assert response.headers["connection"] == "close"
            assert response.read()[:4] == b"RIFF"
            connection.close()

        with pytest.raises(ssl.SSLCertVerificationError):
            connect(ca=other / "ca.pem")
        with pytest.raises(ssl.SSLCertVerificationError):
            connect(name="other.local")

        plain = http.client.HTTPConnection("127.0.0.1", port, timeout=5)
        with pytest.raises((http.client.HTTPException, ConnectionError)):
            plain.request("GET", "/health")
            plain.getresponse()
        plain.close()
    finally:
        server.terminate()
        try:
            server.wait(5)
        except subprocess.TimeoutExpired:
            server.kill()
            server.wait(5)

    log_text = log_path.read_text()
    assert secret not in log_text
    # The request IDs were the names of the TLS versions.
    assert "TLSv1" not in log_text


@pytest.mark.parametrize("path", ["/api/v2/health", VOICE])
def test_a_path_prefix_does_not_skip_authentication(path):
    client = TestClient(create_app(device_secret=SECRET), root_path="/wearable")
    method = "POST" if path == VOICE else "GET"
    for url in (path, "/wearable" + path):
        response = client.request(method, url, content=make_wav(), headers=headers(X_Device_Secret=None))
        assert response.status_code == 401
    response = client.request(method, "/wearable" + path, content=make_wav(), headers=headers())
    assert response.status_code == 200


def test_a_stalled_upload_waits_only_once(monkeypatch):
    monkeypatch.setattr(main, "BODY_TIMEOUT_SECONDS", 0.3)
    body = make_wav()
    sent = []

    async def turn():
        parts = [{"type": "http.request", "body": body[:10], "more_body": True}]

        async def receive():
            if parts:
                return parts.pop()
            await asyncio.Event().wait()

        async def send(message):
            sent.append(message)

        scope = {
            "type": "http",
            "method": "POST",
            "path": VOICE,
            "query_string": b"",
            "headers": [
                (name.lower().encode(), value.encode())
                for name, value in {**headers(), "Content-Length": str(len(body))}.items()
            ],
        }
        await create_app(device_secret=SECRET)(scope, receive, send)

    started = time.monotonic()
    asyncio.run(turn())
    assert sent[0]["status"] == 400
    assert time.monotonic() - started < 0.55
