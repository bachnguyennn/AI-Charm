# Testing

## Rust

Run from the repository root:

```powershell
cargo fmt -- --check
cargo check
cargo test
cargo clippy --all-targets
```

Latest verified result: `cargo test` passed 59 tests covering state
transitions, expressions, audio measurements, touch gestures, geometry boundaries, sprite clipping/scaling, clock and character
layer rendering, eye behavior and gaze bounds, deterministic blink timing, and
QR rendering with independent payload decoding.
Formatting, `cargo check`, and `cargo clippy --all-targets` passed. Clippy
reported unused-code warnings for retained lesson modules and unfinished
features.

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

Interactive simulator behavior, expression layers, broader animation
behavior, speaker output, firmware, and physical hardware remain future test
targets.
