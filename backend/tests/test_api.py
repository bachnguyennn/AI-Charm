from uuid import UUID

import pytest
from fastapi.testclient import TestClient

from app.intents import ACTION_ALLOWLIST, action_for_message, recognize_portfolio_intent
from app.main import create_app


EXPECTED_ACTIONS = {
    "none",
    "show_qr",
    "return_idle",
    "tell_time",
    "dance",
    "sleep",
    "wake",
}


def test_health_and_mock_routes():
    client = TestClient(create_app())

    assert client.get("/health").json() == {"status": "ok", "mode": "mock"}

    chat = client.post("/api/v1/chat", json={"message": "show me my projects"})
    assert chat.status_code == 200
    assert chat.json()["intent"] == "projects"
    assert chat.json()["action"] == "show_qr"
    assert chat.json()["mock"] is True

    assert (
        client.post("/api/v1/synthesize", json={"text": "Hello"}).json()[
            "audio_available"
        ]
        is False
    )


def test_exact_action_allowlist_and_deterministic_portfolio_actions():
    assert ACTION_ALLOWLIST == EXPECTED_ACTIONS
    assert recognize_portfolio_intent("tick://portfolio/projects") == "projects"
    assert (
        recognize_portfolio_intent("https://tick.example/?intent=contact") == "contact"
    )
    assert recognize_portfolio_intent("tick://portfolio/delete_everything") is None
    assert recognize_portfolio_intent("https://tick.example/?intent=unknown") is None

    for phrase in ("portfolio", "show me projects", "contact me", "tick://portfolio/about"):
        assert action_for_message(phrase) == "show_qr"
    assert action_for_message("hello") == "none"
    assert action_for_message("dance") == "dance"
    assert action_for_message("tell me the time") == "tell_time"
    assert action_for_message("go to sleep") == "sleep"
    assert action_for_message("wake up") == "wake"
    assert action_for_message("return to idle") == "return_idle"


def test_chat_rejects_caller_supplied_action():
    client = TestClient(create_app())
    response = client.post(
        "/api/v1/chat",
        json={"message": "hello", "action": "run_arbitrary_command"},
    )
    assert response.status_code == 422


def test_transcribe_returns_mock_text_without_logging_audio(caplog):
    client = TestClient(create_app())
    response = client.post(
        "/api/v1/transcribe",
        files={"audio": ("sample.webm", b"private audio bytes", "audio/webm")},
    )

    assert response.status_code == 200
    assert response.json() == {
        "text": "Tell me about your projects.",
        "mock": True,
    }
    assert "private audio bytes" not in caplog.text
    assert "Tell me about your projects." not in caplog.text


def test_voice_accepts_bounded_multipart_and_returns_typed_mock_response(caplog):
    client = TestClient(create_app())
    response = client.post(
        "/api/v1/voice",
        files={"audio": ("request.webm", b"private voice bytes", "audio/webm")},
    )

    assert response.status_code == 200
    payload = response.json()
    UUID(payload["request_id"])
    assert payload == {
        "request_id": payload["request_id"],
        "transcript": "Show me my portfolio QR code.",
        "response": "Opening the portfolio QR code.",
        "action": "show_qr",
        "emotion": "neutral",
        "audio_url": None,
        "mock": True,
    }
    assert "private voice bytes" not in caplog.text
    assert payload["transcript"] not in caplog.text


def test_transcribe_and_voice_reject_oversized_audio():
    client = TestClient(create_app(max_upload_bytes=16))
    for path in ("/api/v1/transcribe", "/api/v1/voice"):
        response = client.post(
            path,
            files={"audio": ("large.webm", b"x" * 17, "audio/webm")},
        )
        assert response.status_code == 413

    oversized_request = client.post(
        "/api/v1/voice",
        files={"audio": ("large.webm", b"x" * 70_000, "audio/webm")},
    )
    assert oversized_request.status_code == 413


def test_development_is_keyless_and_production_requires_secret():
    client = TestClient(create_app(environment="development", device_secret=None))
    assert client.post("/api/v1/chat", json={"message": "dance"}).status_code == 200

    with pytest.raises(RuntimeError, match="DEVICE_SECRET is required"):
        create_app(environment="production", device_secret=None)
    with pytest.raises(RuntimeError, match="DEVICE_SECRET is required"):
        create_app(environment="production", device_secret="   ")


def test_production_authenticates_api_requests_and_keeps_health_public():
    secret = "local-test-device-secret"
    client = TestClient(
        create_app(environment="production", device_secret=secret)
    )

    assert client.get("/health").status_code == 200
    assert client.post("/api/v1/chat", json={"message": "dance"}).status_code == 401
    assert (
        client.post(
            "/api/v1/chat",
            json={"message": "dance"},
            headers={"X-Device-Secret": "wrong-secret"},
        ).status_code
        == 401
    )
    assert (
        client.post("/api/v1/synthesize", json={"text": "hello"}).status_code
        == 401
    )
    assert (
        client.post(
            "/api/v1/transcribe",
            files={"audio": ("request.webm", b"bounded audio", "audio/webm")},
        ).status_code
        == 401
    )
    authenticated = client.post(
        "/api/v1/chat",
        json={"message": "dance"},
        headers={"X-Device-Secret": secret},
    )
    assert authenticated.status_code == 200
    assert authenticated.json()["action"] == "dance"

    multipart_audio = {"audio": ("request.webm", b"bounded audio", "audio/webm")}
    assert (
        client.post("/api/v1/voice", files=multipart_audio).status_code
        == 401
    )
    authenticated_voice = client.post(
        "/api/v1/voice",
        files=multipart_audio,
        headers={"X-Device-Secret": secret},
    )
    assert authenticated_voice.status_code == 200
    authenticated_transcribe = client.post(
        "/api/v1/transcribe",
        files={"audio": ("request.webm", b"bounded audio", "audio/webm")},
        headers={"X-Device-Secret": secret},
    )
    assert authenticated_transcribe.status_code == 200
