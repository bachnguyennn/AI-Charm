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
- Rust test suite: 121 passed.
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

- Redesigned face on the board at 60 fps, with one 518,400 byte frame in PSRAM;
  times are in [design/performance.md](design/performance.md).
- Speaker: a 440 Hz test tone, heard by the user on 2026-12-31.
- Voice repeat: hold, speak, let go, and Tick says it again with its mouth following
  the sound. The user confirmed that it works on 2026-12-31. Measurements are in
  [HARDWARE.md](HARDWARE.md).

## In progress

- Voice repeat on the board: not tried yet are a full 15 seconds, stopping Tick with
  a tap, and loud speech. The adaptive gain was added after the user's test.
- Battery: only researched, see [HARDWARE.md](HARDWARE.md). The screen dims and the
  animation slows down during sleep; nothing else saves power yet.
- Hardware research: official board data has been consulted; physical board
  revision is not identified.

## Not implemented

- Speech recognition, language model, and speech synthesis.
- Rate limiting and device/client integration.
- ESP32 battery support and Wi-Fi provisioning.
- Cloud deployment and pricing validation.

## Validation and limits

- The desktop Rust code compiles and its tests pass on Windows.
- Rust formatting and Clippy pass on the desktop.
- Backend tests pass locally; backend behavior is deterministic mock behavior.
- Do not infer firmware, Wi-Fi, or battery readiness from the
  desktop simulation.
