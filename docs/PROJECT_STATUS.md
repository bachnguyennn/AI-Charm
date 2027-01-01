# Tick project status

Status snapshot: 2027-01-01. This records implemented and verified behavior,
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
- Rust test suite: 153 passed.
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
different things. Board results are from 2026-12-31 and 2027-01-01, in one home network.

| Requirement | State |
|---|---|
| Recording ends after 15 s while the finger stays down | Hardware-tested: stopped after 15.1 s, 0.6 s before the finger left |
| Setup by phone, saved networks, forgetting them | Hardware-tested with a phone, saving confirmed by the owner. Forgetting only implemented |
| Joins a saved network after a cold start | Hardware-tested after a reset and after losing the network, 4 to 11 s, and after unplugging |
| Secure connection with name, authority, and date check | Hardware-tested: a server with a certificate of another authority and one without encryption were refused, and got neither a request nor the credential. A wrong name or date only desktop-tested |
| Voice turn with the mock backend | Hardware-tested: two turns with a melody, one of them with the QR code |
| Tap, time limit, late or damaged replies | A tap during the reply is hardware-tested and confirmed by the owner: silent after 0.2 s. So are a tap while Tick thinks and the 30 s limit. Replies that were cut short, had another ID, or had status 429 or 503 played nothing. With the server off Tick was silent too, and showed the disconnected face after 10 s, confirmed by the owner. It connected again by itself when the server was back |
| Offline double tap | Hardware-tested without a network and without the server |
| First touch during sleep only wakes | Hardware-tested and confirmed by the owner |
| Offline, connecting, and ready marks | Desktop-tested; no explicit confirmation by the owner yet |
| Real speech and language model | Hardware-tested with the owner's voice: nine questions, nine answers, no errors. The sound began 1.5 to 4.3 s after the finger left |
| Voice | Chosen by the owner on the device |
| Exchangeable providers, quotas, talk that survives a restart | Desktop-tested, with a stand-in for Cloudflare and with the real local models (M4) |
| Sentences are played as they arrive | Hardware-tested and confirmed by the owner (M4) |
| The question is sent while somebody speaks | Hardware-tested and confirmed by the owner. A lost network is back after about 3 s (M4) |
| Cloud server | The owner talked to the staging server with BMO at home: speech, memory, tap, and QR code work. See [DEPLOYMENT.md](DEPLOYMENT.md) (M4) |
| Phone hotspot | Planned (M4) |
| Speaking after half a second of sound | On the board since 2027-01-01. The owner confirmed that talking, stopping by tap, and the clock work. Three answers from a server that was awake began 0.13 to 0.24 s after the reply, before this 1.1 and 1.9 s. See [DEPLOYMENT.md](DEPLOYMENT.md) |
| A sign for what is missing | Desktop-tested. On the board, but not seen there yet |
| Clock and study timer | On the board since 2027-01-01. The owner confirmed the time, the timer, its end after 25 minutes, and the confused face after silence. While awake, it usually runs at about 60 fps, with occasional frames taking up to 52 ms |

Rollback: commit `414fac7`, the last version without a network.

## In progress

- Voice repeat on the board: the 15 second limit is only tested on the desktop.
- Battery: only researched, see [HARDWARE.md](HARDWARE.md). The screen dims and the
  animation slows down during sleep; nothing else saves power yet.
- Hardware research: official board data has been consulted. The board is revision 2.1.

## Not implemented

- Quotas per device, and more than one device.
- ESP32 battery support.

## Validation and limits

- A router that gives out a bad gateway address when it renews a lease can restart Tick.
  Tick checks this only when it joins; the rest must be fixed in the network library.
- The screen blinked while BMO spoke, on the computer's USB port, and then no more. The
  cause is unknown: power, or the picture changing while the panel reads it.
- BMO lost the home network several times while nobody used it. The radio gives
  only "unspecified" as the reason.
- Somebody in Tick's setup network can use up its 16 addresses. Opening setup again helps.
- The desktop Rust code compiles and its tests pass on Windows.
- Rust formatting and Clippy pass on the desktop.
- Backend tests pass locally; backend behavior is deterministic mock behavior.
- Do not infer firmware, Wi-Fi, or battery readiness from the
  desktop simulation.
