# Tick project status

Status snapshot: 2026-12-31. This records implemented and verified behavior,
not the full product vision.

## Completed and verified

- Existing Rust project audited; baseline suite passed 32 tests before the
  current rendering work.
- Rust modules cover events, state transitions, geometry, the face, its motion,
  and the minifb simulator.
- Tick's redesigned face has 13 expressions in the simulator. The owner chose
  concept B, Playful, on 2026-12-31 from [three concepts](design/sheets/concepts.png).
  The design is described in [design/](design/SPEC.md).
- FastAPI backend exists in `backend/` and runs in mock mode with no AI keys.
- Backend provides a bounded mock voice API, exact action allowlist, and
  optional production shared-secret authentication.
- Simulator generates and renders the configured portfolio QR code offline;
  an independent decoder test verifies its payload.
- Simulator supports mouse/keyboard input, gaze, state shortcuts, a debug
  title indicator, an expression preview via `cargo run -- --faces`, and
  terminal mode via `cargo run -- --terminal`.
- Rust test suite: 99 passed.
- Backend test suite: 8 passed.
- ESP32-S3 firmware in `firmware/` runs on a real board; its USB serial output
  and restart after a USB-triggered reset were verified.
- LCD output at 60 fps with the old clock face, with 12 to 15 ms of work per frame, using 1,036,800 bytes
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

- Redesigned face on the board: flashed on 2026-12-31 and running at 60 fps, with
  one 518,400 byte frame in PSRAM; times are in
  [design/performance.md](design/performance.md). Its picture, colors, and
  listening on the board are not confirmed by the user yet. The board results
  above are from the old clock face.
- Hardware research: official board data has been consulted; physical board
  revision is not identified.

## Not implemented

- Speech recognition, language model, speech synthesis,
  and audio playback.
- Rate limiting and device/client integration.
- ESP32 speaker and battery support, and Wi-Fi provisioning.
- Cloud deployment and pricing validation.

## Validation and limits

- The desktop Rust code compiles and its tests pass on Windows.
- Rust formatting passes. Clippy warns that `CharmState::Error` is never
  constructed, because nothing can fail in the simulator yet.
- Backend tests pass locally; backend behavior is deterministic mock behavior.
- Do not infer firmware, Wi-Fi, or battery readiness from the
  desktop simulation.
