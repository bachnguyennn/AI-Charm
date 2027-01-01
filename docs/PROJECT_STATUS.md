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
- Rust test suite: 151 passed.
- Backend test suite: 71 passed.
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
  the sound. The user confirmed the sound, stopping with a tap, and the darker screen
  during sleep on 2026-12-31. Measurements are in
  [HARDWARE.md](HARDWARE.md).

## Wi-Fi and voice turns (milestones M0 to M2)

Planned, implemented, desktop-tested, hardware-tested, and confirmed by the owner are
different things. Nothing in this table has run on the board yet.

| Requirement | State |
|---|---|
| Recording ends after 15 s while the finger stays down | Desktop-tested; not reached on the board |
| Setup by phone, saved networks, forgetting them | Page, codes, and storage format desktop-tested; radio and flash only implemented |
| Joins a saved network after a cold start | Implemented |
| Secure connection with name, authority, and date check | Server side and date arithmetic desktop-tested; the device side only implemented |
| Voice turn with the mock backend | Both ends desktop-tested separately against [PROTOCOL.md](PROTOCOL.md); together not yet |
| Tap, time limit, late or damaged replies | Parsing and states desktop-tested; on the device only implemented |
| Offline double tap | Worked before this change; must be checked again |
| First touch during sleep only wakes | States desktop-tested; on the device only implemented |
| Offline, connecting, and ready marks | Desktop-tested; not seen on the board |
| Real speech, language model, cloud | Planned (M3 and later). The backend is a mock |

Rollback: commit `414fac7`, the last version without a network.

## In progress

- Voice repeat on the board: the 15 second limit is only tested on the desktop.
- Battery: only researched, see [HARDWARE.md](HARDWARE.md). The screen dims and the
  animation slows down during sleep; nothing else saves power yet.
- Hardware research: official board data has been consulted. The board is revision 2.1.

## Not implemented

- Speech recognition, language model, and speech synthesis.
- Quotas per device, and more than one device.
- ESP32 battery support.
- Cloud deployment and pricing validation.

## Validation and limits

- A router that gives out a bad gateway address when it renews a lease can restart Tick.
  Tick checks this only when it joins; the rest must be fixed in the network library.
- Somebody in Tick's setup network can use up its 16 addresses. Opening setup again helps.
- The desktop Rust code compiles and its tests pass on Windows.
- Rust formatting and Clippy pass on the desktop.
- Backend tests pass locally; backend behavior is deterministic mock behavior.
- Do not infer firmware, Wi-Fi, or battery readiness from the
  desktop simulation.
