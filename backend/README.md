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

## HTTPS for the device

The device only talks HTTPS. From `backend\`:

```powershell
uv run --no-project --with-requirements requirements-dev.txt python dev_setup.py
uv run --no-project --with-requirements requirements.txt python serve_local.py
```

`dev_setup.py` creates `.local\` with the certificates, the server key, and
`device.env` with a new device secret. The firmware build needs `device.env` and
`ca.der`. Do not share this folder; Git ignores it. The certificates are valid
for 90 days. After that, run `dev_setup.py --force` and flash the device again,
because the certificates and the secret are new. The key of the certificate
authority is never saved, so nobody can make another certificate with it.

`serve_local.py` listens on port 8443 and prints the addresses of this computer.
Use the one from your Wi-Fi network on the device. Windows asks about the
firewall at the first start. Allow private networks only.

## Version 2

`GET /api/v2/health` and `POST /api/v2/voice` follow `docs/PROTOCOL.md`. Both
always need `X-Device-Secret`, also in development. If `DEVICE_SECRET` is missing
or is not 32 to 128 visible ASCII characters, every version 2 request gets 401.

Without `--ai` the voice endpoint is a mock. It does not listen to the sound. It takes the next
sentence from a list and answers with a melody. Change the list with
`MOCK_SENTENCES="dance;wake up"`. One turn runs at a time. The upload must
arrive within 30 seconds. The last 256 request IDs stay in memory, so run only
one server process.

To test a failure on the device, set `MOCK_FAULT` before the start:

| Value | What happens |
|---|---|
| `slow` | The reply comes after 60 seconds |
| `truncate` | The connection breaks after half of the sound |
| `wrong_id` | The reply has another request ID |
| `busy` | 429 |
| `down` | 503 |

## Real answers

With `--ai` the backend listens, thinks, and speaks with models on this computer.
It needs Python 3.12, [Ollama](https://ollama.com) with `gemma4:12b` (about 8 GB of
graphics memory), and a folder with two unpacked models from the
[sherpa-onnx releases](https://github.com/k2-fsa/sherpa-onnx/releases):

| Folder | Archive |
|---|---|
| `parakeet` | `asr-models`, `sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8` |
| `kokoro` | `tts-models`, `kokoro-multi-lang-v1_0` |

Start Ollama so that only this computer reaches it, then the server:

```powershell
$env:OLLAMA_HOST = "127.0.0.1:11434"; ollama serve
uv run --no-project --python 3.12 --with-requirements requirements.txt --with-requirements requirements-ai.txt python serve_local.py --ai C:\path\to\models
```

On Windows, double-clicking `start-home-server.cmd` in the top folder does both. It expects
the models in a folder `bmo-models` next to this repository and uses Ollama if it is already
running. Closing its window stops the server. If it had to start Ollama, that stays open in
its own small window. The device must have the build for this server, see
[firmware/README.md](../firmware/README.md).

`--voice` takes another voice from `VOICES` in `app/ai.py`. Without `--ai` the backend is the mock.

The last messages are kept for 30 minutes, also over a restart: encrypted in `.local\talk.bin`,
with the key in `.local\talk.key`. Say "forget our talk" to delete them, or set
`BMO_TALK_MINUTES=0` to keep them only in memory.

## Other providers and the cloud

Hearing, thinking, and speaking can be exchanged one by one with the settings in
`app/providers.py`. Cloudflare needs an account, and each request is counted before it is
sent. `app/cloud.py` is the server for a container; the plan and its approval sheet are in
[docs/DEPLOYMENT.md](../docs/DEPLOYMENT.md). To measure without an account there is
a stand-in: `python -m tests.fake_cloudflare 8555 0.6 0.7`.

## Version 1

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

Version 1 is keyless in development. In production, set `APP_ENV=production` and configure
a private `DEVICE_SECRET`; app startup fails if it is missing. Every
`/api/v1/` request must include that value in `X-Device-Secret`; comparison is
constant-time. Serve production traffic only over HTTPS. `/health` remains
public.

Audio request bodies and files are bounded by `MAX_UPLOAD_BYTES` (default
10 MiB; configurable from the environment, maximum 25 MiB). Files are read in
bounded memory-only multipart buffers and closed after processing; the mock
never saves audio or logs transcripts. There are no outbound provider calls, so
provider/network timeouts are not applicable.

Interactive API documentation is available at `/docs`. Run the tests with
`py -m pytest` after you installed `requirements.txt` and `requirements-dev.txt`.
