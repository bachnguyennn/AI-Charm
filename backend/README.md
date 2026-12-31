# Tick mock backend

A standalone FastAPI slice; it does not change or depend on the Rust application.
All endpoints are deterministic mocks and require no API keys. No AI provider is
configured. Chat and voice return a portfolio action, while synthesis and voice
explicitly report that no audio is generated. Transcription returns fixed demo
text rather than decoding the uploaded audio.

## Run locally

Requires Python 3.10 or newer. From `backend\`:

```powershell
py -m venv .venv
.\.venv\Scripts\Activate.ps1
py -m pip install -r requirements.txt
Copy-Item .env.example .env
py -m uvicorn app.main:app --reload --env-file .env
```

The health endpoint is `GET /health`. The versioned endpoints are
`POST /api/v1/transcribe` and `/api/v1/voice` (multipart field `audio`),
`POST /api/v1/chat` (JSON `{"message":"show my projects"}`), and
`POST /api/v1/synthesize` (JSON `{"text":"Hello"}`). Voice returns a typed mock
response with a request ID, fixed transcript/response, selected action,
`neutral` emotion, and a null `audio_url`.

QR links may use `tick://portfolio/{intent}` or a URL containing
`?intent={intent}`. Supported intents are `portfolio`, `projects`, `about`,
`contact`, `resume`, `github`, and `linkedin`. Natural-language aliases use a
fixed local phrase list and map to `show_qr`. Other deterministic device
phrases map only to `return_idle`, `tell_time`, `dance`, `sleep`, or `wake`;
unknown text yields `none`. The complete action allowlist is exactly `none`,
`show_qr`, `return_idle`, `tell_time`, `dance`, `sleep`, and `wake`.

Development is keyless. In production, set `APP_ENV=production` and configure
a private `DEVICE_SECRET`; app startup fails if it is missing. Every
`/api/v1/` request must include that value in `X-Device-Secret`; comparison is
constant-time. Serve production traffic only over HTTPS. `/health` remains
public.

Audio request bodies and files are bounded by `MAX_UPLOAD_BYTES` (default
10 MiB; configurable from the environment, maximum 25 MiB). Files are read in
bounded memory-only multipart buffers and closed after processing; the mock
never saves audio or logs transcripts. There are no outbound provider calls, so
provider/network timeouts are not applicable.

Interactive API documentation is available at `/docs`. Run focused tests with
`py -m pytest`.
