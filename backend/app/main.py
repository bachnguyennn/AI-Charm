"""Minimal, deterministic FastAPI service for the Tick project."""

import asyncio
import hmac
import os
import re
import threading
from collections import deque
from collections.abc import AsyncIterator, Awaitable, Callable, Sequence
from contextlib import AsyncExitStack, asynccontextmanager
from itertools import cycle
from typing import TYPE_CHECKING, Literal
from uuid import UUID, uuid4

from fastapi import FastAPI, File, HTTPException, Request, UploadFile
from fastapi.responses import JSONResponse, Response
from pydantic import BaseModel, ConfigDict, Field
from starlette._utils import get_route_path
from starlette.formparsers import MultiPartParser
from starlette.requests import ClientDisconnect

from .audio import MAX_SAMPLES, MAX_WAV_BYTES, is_voice, melody, pcm, sentence, voice_in, wav
from .intents import ACTION_ALLOWLIST, action_for_message, recognize_portfolio_intent

if TYPE_CHECKING:
    from .ai import Companion, Turn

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

DEFAULT_MOCK_SENTENCES = (
    "What is 17 plus 25?",
    "Show my portfolio",
    "Go to sleep",
)
MOCK_FAULTS = {"", "slow", "truncate", "wrong_id", "busy", "down"}
SLOW_SECONDS = 60
# A device that vanished during its upload must not hold the only turn forever.
BODY_TIMEOUT_SECONDS = 30
# The device gives up after 30 seconds for the whole turn.
AI_SECONDS = 25
# A device that stops reading must not hold the only turn forever.
REPLY_SECONDS = 30
REMEMBER_SECONDS = 3


class StrictModel(BaseModel):
    model_config = ConfigDict(extra="forbid")


class HealthResponse(StrictModel):
    status: Literal["ok"] = "ok"
    mode: Literal["mock", "ai"] = "mock"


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
        if scope["type"] != "http" or get_route_path(scope) not in {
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
    """Require the device secret: version 1 in production, later versions always."""

    def __init__(self, app, environment: str, device_secret: str | None) -> None:
        self.app = app
        self.environment = environment
        self.device_secret = device_secret
        self.v2_enabled = bool(re.fullmatch(r"[!-~]{32,128}", device_secret or ""))

    async def __call__(self, scope, receive, send) -> None:
        # What the router matches, also if the app is served under a prefix.
        path = get_route_path(scope) if scope["type"] == "http" else ""
        is_v2 = path.startswith(("/api/v2/", "/api/v3/"))
        if is_v2 or (
            self.environment == "production" and path.startswith("/api/v1/")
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
            if not authenticated or (is_v2 and not self.v2_enabled):
                response = JSONResponse(
                    status_code=401,
                    content={"detail": "Device authentication required."},
                    headers={"WWW-Authenticate": "Device"},
                )
                await response(scope, receive, send)
                return

        await self.app(scope, receive, send)


class DrainBeforeErrorMiddleware:
    """Throw away the rest of a refused recording before the error is sent.

    Closing a connection while the device still sends makes it lose the status.
    """

    def __init__(self, app) -> None:
        self.app = app

    async def __call__(self, scope, receive, send) -> None:
        if scope["type"] != "http" or get_route_path(scope) not in {
            "/api/v2/voice",
            "/api/v3/voice",
        }:
            await self.app(scope, receive, send)
            return

        deadline = asyncio.get_running_loop().time() + BODY_TIMEOUT_SECONDS
        received = 0
        finished = False

        async def counted_receive():
            nonlocal received, finished
            message = await receive()
            received += len(message.get("body", b""))
            finished = not message.get("more_body", False)
            return message

        async def drain() -> None:
            while not finished and received <= MAX_WAV_BYTES:
                await counted_receive()

        async def send_after_drain(message) -> None:
            if message["type"] == "http.response.start" and message["status"] >= 400:
                try:
                    left = deadline - asyncio.get_running_loop().time()
                    await asyncio.wait_for(drain(), max(left, 0))
                except asyncio.TimeoutError:
                    pass
            await send(message)

        await self.app(scope, counted_receive, send_after_drain)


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


async def _read_voice_body(request: Request, most: int) -> bytes:
    async def read() -> bytes:
        body = bytearray()
        async for chunk in request.stream():
            body += chunk
            if len(body) > most:
                raise HTTPException(status_code=413, detail="Audio is too large.")
        return bytes(body)

    try:
        return await asyncio.wait_for(read(), BODY_TIMEOUT_SECONDS)
    except (asyncio.TimeoutError, ClientDisconnect):
        raise HTTPException(
            status_code=400, detail="The audio did not arrive."
        ) from None


async def _client_left_within(request: Request, seconds: float) -> bool:
    async def wait_for_disconnect() -> None:
        while (await request.receive())["type"] != "http.disconnect":
            pass

    try:
        await asyncio.wait_for(wait_for_disconnect(), seconds)
    except asyncio.TimeoutError:
        return False
    return True


class _AiTurns:
    """Runs one turn at a time next to the server, and lets the device leave."""

    def __init__(self, ai: "Companion") -> None:
        self.ai = ai
        self.work: asyncio.Future | None = None

    @asynccontextmanager
    async def turn(
        self, request: Request, sound: bytes
    ) -> AsyncIterator[Callable[[], Awaitable]]:
        """Give a function that waits for the next part of the answer.

        First comes the `Turn`, then the sound of every sentence, and None at the end.
        """
        loop = asyncio.get_running_loop()
        deadline = loop.time() + AI_SECONDS
        cancelled = threading.Event()
        parts: asyncio.Queue = asyncio.Queue()

        async def watch() -> None:
            try:
                await _client_left_within(request, AI_SECONDS)
            finally:
                # At once, so that the worker does not begin another step.
                cancelled.set()

        left = asyncio.ensure_future(watch())

        async def unless_gone(work: asyncio.Future | None) -> None:
            if work:
                await asyncio.wait({work, left}, return_when=asyncio.FIRST_COMPLETED)
            # Lets a device that left at the same moment count as gone.
            await asyncio.sleep(0)
            if left.done() or loop.time() >= deadline:
                raise HTTPException(status_code=503, detail="Service unavailable.")

        def work() -> None:
            end = None
            try:
                for part in self.ai.answer(sound, cancelled):
                    loop.call_soon_threadsafe(parts.put_nowait, part)
            except Exception as error:
                end = error
            loop.call_soon_threadsafe(parts.put_nowait, end)

        async def next_part():
            waiting = asyncio.ensure_future(parts.get())
            try:
                await unless_gone(waiting)
            finally:
                waiting.cancel()
            part = waiting.result()
            if isinstance(part, Exception):
                raise HTTPException(status_code=503, detail="Service unavailable.")
            return part

        try:
            # A step of a turn that was given up cannot be interrupted, so wait for it.
            # Only the one turn that holds the lock waits here, so nothing piles up.
            # shortcut: a model that hangs forever blocks all turns until a restart, use a
            # separate process before anybody else depends on this server.
            await unless_gone(self.work)
            self.work = asyncio.ensure_future(asyncio.to_thread(work))
            self.work.add_done_callback(self._forget)
            yield next_part
        finally:
            cancelled.set()
            left.cancel()

    def _forget(self, work: asyncio.Future) -> None:
        # Nobody may be left to ask for the error, and neither it nor the sound may stay.
        if not work.cancelled():
            work.exception()
        if self.work is work:
            self.work = None


class _TruncatedResponse(Response):
    """Promise the whole body but send half; the server then drops the connection."""

    async def __call__(self, scope, receive, send) -> None:
        await send(
            {
                "type": "http.response.start",
                "status": self.status_code,
                "headers": self.raw_headers,
            }
        )
        await send(
            {
                "type": "http.response.body",
                "body": self.body[: len(self.body) // 2],
                "more_body": True,
            }
        )


class _SentencesResponse(Response):
    """Send every sentence as soon as it is there. Only a complete reply has an end.

    `turn` holds what this turn needs, like the lock, until the reply is over.
    """

    media_type = "application/vnd.bmo.sentences"

    def __init__(
        self, turn: AsyncExitStack, first, next_part, finish, headers: dict[str, str]
    ) -> None:
        super().__init__(headers=headers)
        del self.headers["content-length"]
        self.turn, self.first = turn, first
        self.next_part, self.finish = next_part, finish

    async def __call__(self, scope, receive, send) -> None:
        async with self.turn:
            try:
                await asyncio.wait_for(self._send_all(send), REPLY_SECONDS)
            except asyncio.TimeoutError:
                pass

    async def _send_all(self, send) -> None:
        await send(
            {
                "type": "http.response.start",
                "status": self.status_code,
                "headers": self.raw_headers,
            }
        )
        part = self.first
        try:
            while part is not None:
                body = {"body": sentence(part), "more_body": True}
                await send({"type": "http.response.body", **body})
                part = await self.next_part()
        except HTTPException:
            # The status is already sent. Without the end the device knows.
            return
        # Before the end, so that the next question never finds this turn running.
        await self.finish()
        await send({"type": "http.response.body", "body": sentence(b"")})


def create_app(
    max_upload_bytes: int = MAX_UPLOAD_BYTES,
    *,
    environment: str | None = None,
    device_secret: str | None = None,
    mock_sentences: Sequence[str] | None = None,
    mock_fault: str | None = None,
    ai: "Companion | None" = None,
    is_open: Callable[[], bool] = lambda: True,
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

    fault = os.getenv("MOCK_FAULT", "") if mock_fault is None else mock_fault
    if fault not in MOCK_FAULTS:
        raise RuntimeError("MOCK_FAULT is not a known fault")
    if fault and app_environment == "production":
        raise RuntimeError("MOCK_FAULT is not allowed when APP_ENV=production")
    if fault and ai:
        raise RuntimeError("MOCK_FAULT works only without AI")
    mode = "ai" if ai else "mock"
    ai_turns = _AiTurns(ai) if ai else None
    env_sentences = [
        sentence.strip()
        for sentence in os.getenv("MOCK_SENTENCES", "").split(";")
        if sentence.strip()
    ]
    sentences = cycle(mock_sentences or env_sentences or DEFAULT_MOCK_SENTENCES)
    # shortcut: one process only, share the lock and the IDs before adding workers.
    turn_lock = asyncio.Lock()
    recent_ids: deque[str] = deque(maxlen=256)

    # In public there is no list of what this server can do.
    hidden = {"openapi_url": None} if app_environment == "production" else {}
    application = FastAPI(title="Tick Mock API", version="0.1.0", **hidden)
    application.add_middleware(
        UploadLimitMiddleware,
        max_bytes=max_upload_bytes,
    )
    application.add_middleware(
        DeviceAuthMiddleware,
        environment=app_environment,
        device_secret=configured_secret,
    )
    # Added last, so it is outermost and also covers the 401.
    application.add_middleware(DrainBeforeErrorMiddleware)

    def refuse_if_closed() -> None:
        if not is_open():
            raise HTTPException(status_code=503, detail="No free time left.")

    @application.get("/health", response_model=HealthResponse)
    async def health() -> HealthResponse:
        return HealthResponse(mode=mode)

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

    @application.get("/api/v2/health", response_model=HealthResponse)
    async def health_v2() -> HealthResponse:
        refuse_if_closed()
        return HealthResponse(mode=mode)

    @asynccontextmanager
    async def checked_turn(request: Request, may_stream: bool = False):
        """Everything up to the answer. Gives the ID and the samples of the recording."""
        refuse_if_closed()
        content_type = request.headers.get("content-type", "").lower()
        # Plain samples, sent while somebody speaks, so nobody knows yet how many.
        is_stream = may_stream and content_type == "audio/pcm"
        content_length = request.headers.get("content-length")
        if not is_stream:
            if content_type != "audio/wav":
                raise HTTPException(status_code=415, detail="audio/wav is required.")
            if content_length is None:
                raise HTTPException(
                    status_code=411, detail="Content-Length is required."
                )
            if not re.fullmatch(r"[0-9]{1,18}", content_length):
                raise HTTPException(status_code=400, detail="Bad Content-Length.")
            if int(content_length) > MAX_WAV_BYTES:
                raise HTTPException(status_code=413, detail="Audio is too large.")
        request_id = request.headers.get("x-request-id", "")
        if not re.fullmatch(r"[A-Za-z0-9-]{1,64}", request_id):
            raise HTTPException(status_code=400, detail="Bad X-Request-ID.")
        # Before the lock: a device that lost its network may already be back, while its
        # first try still seems to send.
        # shortcut: one device, so nobody limits how many send at once; do that before
        # others get a credential.
        if is_stream:
            body = await _read_voice_body(request, MAX_SAMPLES * 2)
        if fault == "busy" or turn_lock.locked():
            raise HTTPException(
                status_code=429,
                detail="Another turn is running.",
                headers={"Retry-After": "1"},
            )

        async with turn_lock:
            if not is_stream:
                body = await _read_voice_body(request, MAX_WAV_BYTES)
            if is_stream:
                voice = body if is_voice(body) else None
            else:
                voice = voice_in(body) if len(body) == int(content_length) else None
            if voice is None:
                raise HTTPException(status_code=400, detail="Not valid audio.")
            if request_id in recent_ids:
                raise HTTPException(
                    status_code=409, detail="This X-Request-ID was already used."
                )
            recent_ids.append(request_id)
            # Somebody can speak for 15 seconds, and the free time can end meanwhile.
            refuse_if_closed()

            if fault == "down" or (
                fault == "slow" and await _client_left_within(request, SLOW_SECONDS)
            ):
                raise HTTPException(status_code=503, detail="Service unavailable.")

            yield request_id, voice

    @asynccontextmanager
    async def answer(request: Request, sound: bytes):
        """Give what the reply says about itself, its first sentence, a function for
        the next ones, and one to call when everything is sent."""
        if ai_turns:
            async with ai_turns.turn(request, sound) as next_sound:

                async def next_part() -> bytes | None:
                    part = await next_sound()
                    return None if part is None else pcm(part)

                async def finish() -> None:
                    try:
                        work = asyncio.to_thread(ai.remember, turn)
                        await asyncio.wait_for(work, REMEMBER_SECONDS)
                    except asyncio.TimeoutError:
                        pass  # the answer is good, and the work goes on by itself

                turn = await next_sound()
                # Waits, because an error can only be sent before the first sentence.
                yield turn.action, turn.emotion, await next_part(), next_part, finish
            return

        action = action_for_message(next(sentences))
        tune = melody(action)
        # Two parts, to test the seam.
        half = len(tune) // 4 * 2
        parts = iter([tune[:half], tune[half:]])

        async def next_half() -> bytes | None:
            return next(parts, None)

        async def nothing() -> None:
            pass

        emotion = "happy" if action == "show_qr" else "neutral"
        yield action, emotion, next(parts), next_half, nothing

    def about(request_id: str, action: str, emotion: str) -> dict[str, str]:
        return {
            "X-Request-ID": "wrong-id" if fault == "wrong_id" else request_id,
            "X-Action": action,
            "X-Emotion": emotion,
            "X-Expires-In": "30",
            "X-Reply-Source": mode,
        }

    @application.post("/api/v2/voice")
    async def voice_v2(request: Request) -> Response:
        """The whole reply as one file."""
        async with checked_turn(request) as (request_id, voice):
            async with answer(request, voice) as (action, emotion, part, more, finish):
                sound = bytearray()
                while part is not None:
                    sound += part
                    part = await more()
                await finish()
            response_type = _TruncatedResponse if fault == "truncate" else Response
            return response_type(
                wav(bytes(sound)),
                media_type="audio/wav",
                headers=about(request_id, action, emotion),
            )

    @application.post("/api/v3/voice")
    async def voice_v3(request: Request) -> Response:
        """Every sentence as soon as it is ready."""
        async with AsyncExitStack() as stack:
            request_id, voice = await stack.enter_async_context(
                checked_turn(request, may_stream=True)
            )
            action, emotion, first, more, finish = await stack.enter_async_context(
                answer(request, voice)
            )
            if fault == "truncate":

                async def more():
                    raise HTTPException(status_code=503)

            # From here on the response holds the lock.
            return _SentencesResponse(
                stack.pop_all(), first, more, finish, about(request_id, action, emotion)
            )

    return application


app = create_app()
