# Tick

Tick is a desktop-first Rust simulator for a future wearable ESP32-S3
companion. The current simulator uses `minifb` to render a 360 x 360 round
display that is Tick's whole face: dark green eyes and a crooked smile on mint,
with 13 expressions that blend into each other.

![Tick's expressions](docs/design/sheets/expressions.png)

A separate FastAPI backend provides mock responses, or real answers from local models.

## Current features

- 13 expressions from one small set of numbers, drawn with smooth edges.
- Blinking, glances, breathing, and interruptible changes from a seeded,
  testable animator.
- Only the changed parts of the screen are redrawn.
- Tick gets sleepy after a minute without a touch, then sleeps until the next one.
- Offline portfolio QR display with an independent decode test.
- A FastAPI backend with request validation: a mock, or real answers from local models.
  A version for the cloud runs as a test.
- On the board: Wi-Fi setup by phone and voice turns over HTTPS with that mock.
- Optional real speech and answers from models on your computer, see `backend/README.md`.
  What was tested on the board is in [the status](docs/PROJECT_STATUS.md).

Features still planned include real speech processing. Firmware in
[firmware/](./firmware/README.md) draws Tick on the ESP32-S3 board's screen.

## Requirements

- Rust stable toolchain and Cargo.
- Python 3.10+ for the mock backend.
- Windows or macOS for the desktop simulator.

## Run the simulator

```powershell
cargo run
```

Press **Escape** or close the window to exit. To launch the retained terminal
simulator instead, run:

```powershell
cargo run -- --terminal
```

Simulator controls:

- Hold/release **Space** or the left mouse button to simulate button input.
- After you let go, Tick thinks for 3 seconds, speaks for 4, then goes idle.
  **R** skips the thinking and **Enter** skips the speaking.
- **Q** displays the configured portfolio QR code.
- **Arrow keys** or mouse movement lead the eyes; **C** lets Tick look around freely.
- **Tab** goes to the next page: face, clock, and study timer. On the timer, **T** starts
  and pauses, and **Backspace** sets it back to 25 minutes.
- **D** toggles the debug indicator in the window title.
- The QR state automatically returns to Idle after five seconds.

To preview every expression without a conversation, run `cargo run -- --faces`:
**Left/Right** change the expression, **Space** adds a made-up voice, holding the
mouse leads the eyes, **A** stops the animation, and **S** saves a screenshot.

To change how Tick looks, edit the table `proportions` in `src/face.rs` (one row
per expression) and the colors above it. Timing is at the top of `src/motion.rs`,
and when each expression appears is in `expression` in `src/state.rs`. Then update
the pictures with [uv](https://docs.astral.sh/uv/):

```powershell
cargo run --release -- --export target/faces
uv run tools/contact_sheet.py target/faces docs/design/sheets
```

## Run the backend

From `backend\` on Windows:

```powershell
py -m venv .venv
.\.venv\Scripts\Activate.ps1
py -m pip install -r requirements.txt
py -m uvicorn app.main:app --reload
```

On macOS:

```sh
python3 -m venv .venv
source .venv/bin/activate
python3 -m pip install -r requirements.txt
python3 -m uvicorn app.main:app --reload
```

The backend calls no AI provider in the internet and never saves uploaded audio. Started
this way it is a mock, and its only sounds are melodies. Production mode requires a configured device secret for
versioned API routes. See [backend/README.md](./backend/README.md) for endpoint
details and tests. Do not expose development mode publicly.

## Verify

```powershell
cargo fmt -- --check
cargo check
cargo test
cargo clippy --all-targets
```

For Python, from `backend\`:

```powershell
py -m pytest -q
```

## Architecture

```text
main -> simulator -> motion -> face
                  -> painter -> face -> raster
                  -> QR + geometry
                   -> event + state (shared transitions)
display (terminal path, retained for later)
backend/ (independent FastAPI mock, used by the board)
```

See [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) and
[docs/PROJECT_STATUS.md](./docs/PROJECT_STATUS.md) for current details.

## Hardware

The intended target is the Waveshare ESP32-S3-Touch-LCD-1.85, SKU 28514.
The firmware (screen, touch, microphone, and speaker) is described in [firmware/README.md](./firmware/README.md).
Hold the screen, speak, and let go: Tick asks the backend, which answers with
a melody, or with speech when it runs with local models. Battery use is not implemented. **Read [docs/HARDWARE.md](./docs/HARDWARE.md) before
connecting a battery:** older boards charge it too fast.

## Known limitations

- The simulator's state controls are shortcuts. It has no microphone or speaker,
  so its listening and speaking faces follow a made-up voice.
- The backend's shared-secret authentication is a development
  boundary, not a substitute for a production device identity system.
- Real answers need a computer with the models in the same network. The desktop
  simulator does not use them.
- `cargo check` and Clippy report unused-code warnings for retained modules
  and unfinished features.
# AI-Charm
