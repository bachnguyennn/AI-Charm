# Testing

## Rust

Run from the repository root:

```powershell
cargo fmt -- --check
cargo check
cargo test
cargo clippy --all-targets
```

Latest verified result: `cargo test` passed 121 tests covering state transitions,
face geometry, smooth drawing and clipping, blinking, expression changes and their
interruption, gaze limits, partial redraws, the pixel budget per frame, frame-rate
independence, audio measurements, recording limits, playback gain, fades, and
cancelling, the mouth following a sound, touch gestures, and QR rendering with
independent payload decoding. 24 of them still test the previous clock theme.
Formatting, `cargo check`, and `cargo clippy --all-targets` passed.

How the face looks is reviewed from exported pictures, as described in the
`visual-regression-review` skill and the reviews in `docs/design/`.

## Python mock backend

From `backend\`:

```powershell
py -m pip install -r requirements.txt
py -m pytest -q
```

Latest verified result: 8 tests passed. Pytest reported a Starlette/httpx
test-client deprecation warning. The backend is a mock; these tests do not
validate actual transcription, AI responses, synthesis, or deployed-network
security.

## Not yet covered

Interactive simulator behavior and the firmware drivers have no automatic tests. The
drivers are checked on the board, with the serial log and by a person.

## On the board

After every change to the firmware, check the log for 301 frames per 5 seconds
(151 while Tick sleeps), no errors, and no second start. Then:

| Step | Expected |
|---|---|
| Wait | Blinking, then sleepy after 60 s, asleep with a darker screen after 75 s |
| Touch | Wakes up, eyes follow the finger |
| Hold, speak, let go | The same words, same speed, mouth closed in pauses, then a smile |
| Hold in silence | Nothing is played |
| Hold and speak for more than 15 s | Stops listening by itself, plays 15 s |
| Tap while Tick speaks | Stops within about a tenth of a second, no QR code |
| Double tap | QR code for 20 s, no recording |
| Several recordings, then the RESET button | Still works |

A log without errors does not prove clear sound. A person has to listen.
