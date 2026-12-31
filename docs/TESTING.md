# Testing

## Rust

Run from the repository root:

```powershell
cargo fmt -- --check
cargo check
cargo test
cargo clippy --all-targets
```

Latest verified result: `cargo test` passed 99 tests covering state transitions,
face geometry, smooth drawing and clipping, blinking, expression changes and their
interruption, gaze limits, partial redraws, the pixel budget per frame, frame-rate
independence, audio measurements, touch gestures, and QR rendering with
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

Interactive simulator behavior, speaker output, firmware, and physical hardware
remain future test targets.
