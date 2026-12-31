"""Minimal, deterministic FastAPI service for the Tick project."""

import hmac
import os
from typing import Literal
from uuid import UUID, uuid4

from fastapi import FastAPI, File, HTTPException, UploadFile
from fastapi.responses import JSONResponse
from pydantic import BaseModel, ConfigDict, Field
from starlette.formparsers import MultiPartParser

from .intents import ACTION_ALLOWLIST, action_for_message, recognize_portfolio_intent

Intent = Literal[
    "portfolio", "projects", "about", "contact", "resume", "github", "linkedin"
]
Action = Literal[
    "none", "show_qr", "return_idle", "tell_time", "dance", "sleep", "wake"
]
Emotion = Literal["neutral"]

DEFAULT_MAX_UPLOAD_BYTES = 10 * 1024 * 1024
MAX_UPLOAD_BYTES = int(os.getenv("MAX_UPLOAD_BYTES", str(DEFAULT_MAX_UPLOAD_BYTES)))
if not 1 <= MAX_UPLOAD_BYTES <= 25 * 1024 * 1024:
    raise RuntimeError("MAX_UPLOAD_BYTES must be between 1 byte and 25 MiB")
_MAX_MULTIPART_OVERHEAD = 64 * 1024
# Keep the bounded multipart body in memory instead of allowing temporary-file rollover.
MultiPartParser.spool_max_size = 25 * 1024 * 1024 + _MAX_MULTIPART_OVERHEAD


class StrictModel(BaseModel):
    model_config = ConfigDict(extra="forbid")


class HealthResponse(StrictModel):
    status: Literal["ok"] = "ok"
    mode: Literal["mock"] = "mock"


class TranscribeResponse(StrictModel):
    text: str
    mock: Literal[True] = True


class ChatRequest(StrictModel):
    message: str = Field(min_length=1, max_length=2000)


class ChatResponse(StrictModel):
    reply: str
    intent: Intent | None
    action: Action
    mock: Literal[True] = True


class SynthesizeRequest(StrictModel):
    text: str = Field(min_length=1, max_length=4000)


class SynthesizeResponse(StrictModel):
    mock: Literal[True] = True
    audio_available: Literal[False] = False
    detail: str = "Speech generation is not configured in this mock backend."


class VoiceResponse(StrictModel):
    request_id: UUID
    transcript: str
    response: str
    action: Action
    emotion: Emotion
    audio_url: str | None = None
    mock: Literal[True] = True


_REPLIES = {
    "portfolio": "This mock portfolio has no project data configured yet.",
    "projects": "Project details are not configured in this mock backend.",
    "about": "About details are not configured in this mock backend.",
    "contact": "Contact details are not configured in this mock backend.",
    "resume": "Resume details are not configured in this mock backend.",
    "github": "GitHub details are not configured in this mock backend.",
    "linkedin": "LinkedIn details are not configured in this mock backend.",
}


def _chat(message: str) -> ChatResponse:
    intent = recognize_portfolio_intent(message)
    reply = _REPLIES.get(
        intent,
        "I can help with the portfolio, projects, about, contact, resume, GitHub, or LinkedIn.",
    )
    action = action_for_message(message)
    if action not in ACTION_ALLOWLIST:
        action = "none"
    return ChatResponse(
        reply=reply,
        intent=intent,
        action=action,
    )


class UploadLimitMiddleware:
    """Bound transcribe and voice request bodies, including chunked uploads."""

    def __init__(self, app, max_bytes: int) -> None:
        self.app = app
        self.max_request_bytes = max_bytes + _MAX_MULTIPART_OVERHEAD

    async def __call__(self, scope, receive, send) -> None:
        if scope["type"] != "http" or scope["path"] not in {
            "/api/v1/transcribe",
            "/api/v1/voice",
        }:
            await self.app(scope, receive, send)
            return

        content_length = next(
            (
                value.decode("latin-1")
                for name, value in scope.get("headers", [])
                if name.lower() == b"content-length"
            ),
            None,
        )
        if content_length is not None:
            try:
                too_large = int(content_length) > self.max_request_bytes
            except ValueError:
                too_large = True
            if too_large:
                response = JSONResponse(
                    status_code=413, content={"detail": "Upload is too large."}
                )
                await response(scope, receive, send)
                return

        received = 0

        async def limited_receive():
            nonlocal received
            message = await receive()
            if message["type"] == "http.request":
                received += len(message.get("body", b""))
                if received > self.max_request_bytes:
                    raise HTTPException(status_code=413, detail="Upload is too large.")
            return message

        await self.app(scope, limited_receive, send)


class DeviceAuthMiddleware:
    """Require the configured device secret on API routes in production."""

    def __init__(self, app, environment: str, device_secret: str | None) -> None:
        self.app = app
        self.environment = environment
        self.device_secret = device_secret

    async def __call__(self, scope, receive, send) -> None:
        if (
            self.environment == "production"
            and scope["type"] == "http"
            and scope["path"].startswith("/api/v1/")
        ):
            supplied = next(
                (
                    value
                    for name, value in scope.get("headers", [])
                    if name.lower() == b"x-device-secret"
                ),
                b"",
            )
            expected = (self.device_secret or "").encode("utf-8")
            authenticated = hmac.compare_digest(supplied, expected)
            if not authenticated:
                response = JSONResponse(
                    status_code=401,
                    content={"detail": "Device authentication required."},
                    headers={"WWW-Authenticate": "Device"},
                )
                await response(scope, receive, send)
                return

        await self.app(scope, receive, send)


async def _consume_audio(audio: UploadFile, max_upload_bytes: int) -> None:
    try:
        if audio.content_type and not (
            audio.content_type.startswith("audio/")
            or audio.content_type == "application/octet-stream"
        ):
            raise HTTPException(status_code=415, detail="An audio file is required.")

        size = 0
        while chunk := await audio.read(64 * 1024):
            size += len(chunk)
            if size > max_upload_bytes:
                raise HTTPException(status_code=413, detail="Audio file is too large.")
    finally:
        await audio.close()


def create_app(
    max_upload_bytes: int = MAX_UPLOAD_BYTES,
    *,
    environment: str | None = None,
    device_secret: str | None = None,
) -> FastAPI:
    if not 1 <= max_upload_bytes <= 25 * 1024 * 1024:
        raise ValueError("max_upload_bytes must be between 1 byte and 25 MiB")

    app_environment = (
        environment or os.getenv("APP_ENV", "development")
    ).strip().lower()
    if app_environment not in {"development", "production"}:
        raise RuntimeError("APP_ENV must be 'development' or 'production'")
    configured_secret = device_secret or os.getenv("DEVICE_SECRET")
    if (
        app_environment == "production"
        and (configured_secret is None or not configured_secret.strip())
    ):
        raise RuntimeError("DEVICE_SECRET is required when APP_ENV=production")

    application = FastAPI(title="Tick Mock API", version="0.1.0")
    application.add_middleware(
        UploadLimitMiddleware,
        max_bytes=max_upload_bytes,
    )
    application.add_middleware(
        DeviceAuthMiddleware,
        environment=app_environment,
        device_secret=configured_secret,
    )

    @application.get("/health", response_model=HealthResponse)
    async def health() -> HealthResponse:
        return HealthResponse()

    @application.post("/api/v1/transcribe", response_model=TranscribeResponse)
    async def transcribe(audio: UploadFile = File(...)) -> TranscribeResponse:
        await _consume_audio(audio, max_upload_bytes)
        # Fixed demo output: uploaded bytes are neither decoded nor retained.
        return TranscribeResponse(text="Tell me about your projects.")

    @application.post("/api/v1/chat", response_model=ChatResponse)
    async def chat(request: ChatRequest) -> ChatResponse:
        return _chat(request.message)

    @application.post("/api/v1/synthesize", response_model=SynthesizeResponse)
    async def synthesize(request: SynthesizeRequest) -> SynthesizeResponse:
        return SynthesizeResponse()

    @application.post("/api/v1/voice", response_model=VoiceResponse)
    async def voice(audio: UploadFile = File(...)) -> VoiceResponse:
        await _consume_audio(audio, max_upload_bytes)
        transcript = "Show me my portfolio QR code."
        action = action_for_message(transcript)
        if action not in ACTION_ALLOWLIST:
            action = "none"
        return VoiceResponse(
            request_id=uuid4(),
            transcript=transcript,
            response="Opening the portfolio QR code.",
            action=action,
            emotion="neutral",
            audio_url=None,
        )

    return application


app = create_app()
