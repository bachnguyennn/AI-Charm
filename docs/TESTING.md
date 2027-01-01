# Testing

## Rust

Run from the repository root:

```powershell
cargo fmt -- --check
cargo check
cargo test
cargo clippy --all-targets
```

Latest verified result: `cargo test` passed 153 tests covering state transitions,
face geometry, smooth drawing and clipping, blinking, expression changes and their
interruption, gaze limits, partial redraws, the pixel budget per frame, frame-rate
independence, audio measurements, recording limits, playback gain, fades, and
cancelling, the mouth following a sound, touch gestures, replies and time answers with
wrong or hostile content, the setup page's requests, saved networks with damaged data, and QR rendering with
independent payload decoding. 24 of them still test the previous clock theme.
Formatting, `cargo check`, and `cargo clippy --all-targets` passed.

How the face looks is reviewed from exported pictures, as described in the
`visual-regression-review` skill and the reviews in `docs/design/`.

## Python mock backend

From `backend\`:

```powershell
py -m pip install -r requirements.txt -r requirements-dev.txt
py -m pytest -q
```

Latest verified result: 151 tests passed, some of them over real HTTPS
with a wrong authority, a wrong name, and without encryption. Pytest reported a Starlette/httpx
test-client deprecation warning. Cloudflare and Azure are stand-ins on the same computer:
the tests check the documented formats, not the real services, and no speech model runs.

## Not yet covered

Interactive simulator behavior and the firmware drivers have no automatic tests. The
drivers are checked on the board, with the serial log and by a person.

## On the board

After every change to the firmware, check the log for 301 frames per 5 seconds
(151 while Tick sleeps), no errors, and no second start. Then:

| Step | Expected |
|---|---|
| Wait | Blinking, then sleepy after 60 s, asleep with a darker screen after 75 s |
| Touch while asleep, also a long one | Only wakes up, no recording |
| Touch | Wakes up, eyes follow the finger |
| Hold, speak, let go | Test server on: a melody with a moving mouth, then a smile. Off: the disconnected face |
| Hold in silence | Nothing is played |
| Hold and speak for 20 s | Stops listening by itself after 15 s, finger still down |
| Tap while Tick speaks | Stops within about a tenth of a second, no QR code |
| Double tap | QR code for 20 s, no recording |
| Touch, swipe, or tap fast while a code is shown | It closes and stays closed |
| Several recordings, then the RESET button | Still works, joins the network by itself |
| Double tap, then hold the code for 2 s | A new code: the setup network. After the phone joined: the page |
| Touch during setup | Closes it; the phone loses the network |
| Hold the setup code for 5 s | All saved networks are forgotten |
| Tap while Tick thinks | Idle at once; no late sound |
| Switch the server off, ask | Disconnected face, hollow ring; ready again within a minute of switching it on |
| Server with `MOCK_FAULT` set to `slow`, `wrong_id`, `busy`, `down` | Never a sound; worried face |
| `MOCK_FAULT` set to `truncate` | The first half of the melody, then the worried face |
| Ask for two sentences, tap during the first | Silent at once, and the second never comes |
| Double tap without a network | The portfolio code |
| Swipe left three times, then right | Clock, timer, face, timer; the time and the date are right |
| On the timer: tap, tap, double tap | It runs, pauses, and goes back to 25:00 |
| Start the timer, then ask a question | Tick answers, and the timer has gone on |
| Let the timer end | Four notes and an excited face, whatever the page |
| Hold without speaking | A confused face, not a smile |
| Ask with the server off, then without Wi-Fi | `NO SERVER`, then `NO WIFI`, for three seconds each |
| Ask for a long answer on a slow network | At most one pause in a sentence, and no clicks |

To test the microphone and speaker without a network, use
`--features echo`: Tick repeats the same words.

A log without errors does not prove clear sound. A person has to listen.
