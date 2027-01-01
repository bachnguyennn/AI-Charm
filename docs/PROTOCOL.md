# Device protocol, versions 2 and 3

One voice turn is one HTTPS request. The backend and the firmware are both tested
against this page. Version 1 (`/api/v1/`) stays as it is for the desktop and its tests.

## Connection

- TLS 1.2 or newer. The device trusts exactly one certificate authority, checks the
  server name, and never falls back to plain HTTP.
- HTTP/1.1. The device sends `Connection: close`. Every response has a `Content-Length`,
  except a good one from version 3.
- `X-Device-Secret` carries the device credential, 32 to 128 visible ASCII characters.
  Versions 2 and 3 always need it, also in development. Without a configured secret each
  of their requests gets 401. It never appears in a URL or a log.

## GET /health

Public. `{"status":"ok","mode":"mock"}`, or `"ai"` with real models, and nothing else.

## GET /api/v2/health

The same body, but only with the right credential. The device looks only at the status. The device calls it after it joined
a network, or at its first recording after that if the server is in the cloud. Only then it shows that
it is ready. 503 means that the server's free time is used up.

## POST /api/v2/voice

Request:

| Part | Value |
|---|---|
| `Content-Type` | `audio/wav` |
| `Content-Length` | Required. At most 480,044 |
| `X-Request-ID` | 1 to 64 characters from `A-Z a-z 0-9 -`. New for every turn |
| Body | WAV: PCM, 16 bit little endian, mono, 16,000 Hz, 1 to 240,000 samples |

Response 200:

| Part | Value |
|---|---|
| `Content-Type` | `audio/wav` |
| `Content-Length` | Exact |
| `X-Request-ID` | The one from the request |
| `X-Action` | `none`, `show_qr`, `return_idle`, `tell_time`, `dance`, `sleep`, or `wake` |
| `X-Emotion` | `neutral`, `happy`, `curious`, or `worried`. The face right after the reply. `neutral` is Tick's usual smile after a talk |
| `X-Expires-In` | Whole seconds, 1 to 60, counted from the arrival of the headers. Until then the sound must start; the action follows right after the sound |
| `X-Reply-Source` | `mock` or `ai` |
| Body | WAV in the same format as the request, 0 to 240,000 samples |

A reply with 0 samples has an action but nothing to say.

One response instead of a second request for the sound: nothing has to be stored on the
server, and there is no address that somebody else could try.

| Status | Meaning | Device |
|---|---|---|
| 400 | Not a valid WAV, a bad `X-Request-ID`, or an upload that is incomplete or too slow | Error |
| 401 | Wrong or missing credential | Error, not ready until the next health check |
| 409 | This `X-Request-ID` is one of the last 256 | Error |
| 411 | No `Content-Length` | Error |
| 413 | Body too large, or more than 240,000 samples | Error |
| 415 | Not `audio/wav`, or for version 3 `audio/pcm` | Error |
| 429 | Another turn is running, or a quota is used up. `Retry-After` in seconds | Error |
| 503 | A service behind the backend failed | Error |

The backend may read the whole upload before it answers with an error.

Errors have a small JSON body `{"detail": "..."}` that never repeats request data.

## POST /api/v3/voice

The same as version 2, except that both ways can begin early. The firmware uses this
version. Version 2 stays for the firmware before it.

The device can send its recording while somebody speaks, when nobody knows yet how long it
will be: `Content-Type: audio/pcm` with `Transfer-Encoding: chunked`. The body is only the
samples, as in a version 2 recording after its header, and at most 15 seconds. An upload without
its last chunk is never used. A WAV as in version 2 works too.

Every sentence of the answer comes as soon as it is spoken:

| Part | Value |
|---|---|
| `Content-Type` | `application/vnd.bmo.sentences` |
| `Transfer-Encoding` | `chunked`, without a `Content-Length` |
| Other headers | As in version 2 |
| Body | For each sentence: the number of samples as 32 bit little endian, then the samples. At last the number 0. At most 240,000 samples in all |

The headers come with the first sentence, so an error before that still has its status. After
that an error ends the connection without the number 0. The device plays what it
already started, then shows an error, and does not do the action.

## Turns

- The device has one turn at a time. It repeats a request only once, with a new
  ID, and only if the connection failed before the device began to send the last chunk, at
  most 5 seconds after the finger let go. So the backend never has the whole question twice.
- A tap, a time limit, or a lost connection ends the turn: the device closes the
  connection and throws away everything that arrives later.
- The device drops a reply when the ID differs, a header is missing or unknown, the
  sound is cut short, or the reply is too old. Nothing of such a reply is done. Sound of
  version 3 that came before the cut can already be playing, and then an error follows.
- The backend checks everything about a request, including its ID, before it would call
  a service that costs money or quota.

## Mock

Without real models the backend ignores what was said. It walks through a fixed
list of sentences, one per turn, and picks the action with the rules in `intents.py`.
The sound is a short melody and never speech, so that nobody can take it for an answer.
