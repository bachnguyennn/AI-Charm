# Tick project status

Status snapshot: 2026-12-31. This records implemented and verified behavior,
not the full product vision.

## Completed and verified

- Existing Rust project audited; baseline suite passed 32 tests before the
  current rendering work.
- Rust modules cover events, state transitions, geometry, sprite rendering,
  layered character drawing, eye state/rendering, blink timing, and the minifb
  simulator.
- Simulator renders the clock face, arms, gloves, eyebrows, smile, both eyes,
  and non-blocking blink updates.
- Eye pupil gaze is clamped so the rectangular pupil stays inside the eye's
  elliptical white.
- FastAPI backend exists in `backend/` and runs in mock mode with no AI keys.
- Backend provides a bounded mock voice API, exact action allowlist, and
  optional production shared-secret authentication.
- Simulator generates and renders the configured portfolio QR code offline;
  an independent decoder test verifies its payload.
- Simulator supports mouse/keyboard input, gaze, state shortcuts, a debug
  title indicator, and terminal mode via `cargo run -- --terminal`.
- Rust test suite: 59 passed.
- Backend test suite: 8 passed.
- ESP32-S3 firmware in `firmware/` runs on a real board; its USB serial output
  and restart after a USB-triggered reset were verified.
- LCD output at 60 fps with 12 to 15 ms of work per frame, using 1,036,800 bytes
  of PSRAM for two frames and 28,800 bytes of internal RAM for transfers. The
  user confirmed colors, orientation, and Tick's blinking face on 2026-12-31.
- Touch input across the whole screen, with Tick's eyes following the finger.
  Confirmed by the user on 2026-12-31.
- Double tap on the board shows the portfolio QR code for 20 seconds, confirmed
  by the user on 2026-12-31.
- Idle, listening, thinking, and speaking faces in the simulator and on the
  board, where holding a finger still starts listening. Confirmed by the user
  on 2026-12-31. Responses are simulated with fixed times.
- Microphone on the board, on only while a finger holds the screen. Tick's eyes,
  bounce, and sound waves follow the voice. Confirmed by the user on 2026-12-31;
  measurements are in [HARDWARE.md](HARDWARE.md).

## In progress

- Facial system: arm animation remains.
- Hardware research: official board data has been consulted; physical board
  revision is not identified.

## Not implemented

- In-window visual debug overlays.
- Speech recognition, language model, speech synthesis,
  and audio playback.
- Rate limiting and device/client integration.
- ESP32 speaker and battery support, and Wi-Fi provisioning.
- Cloud deployment and pricing validation.

## Validation and limits

- The desktop Rust code compiles and its tests pass on Windows.
- Rust formatting passes. Clippy runs with unused-code warnings because some
  earlier lesson modules and the retained terminal mode are not currently used
  by the graphical entry point.
- Backend tests pass locally; backend behavior is deterministic mock behavior.
- No simulator screenshot has been captured.
- Do not infer firmware, Wi-Fi, or battery readiness from the
  desktop simulation.
