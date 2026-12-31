# Tick

Tick is a desktop-first Rust simulator for a future wearable ESP32-S3
companion. The current simulator uses `minifb` to render a 360 x 360 round
display with an orange clock face, hour markings, cream eyes, and a
time-driven blink, plus arms with cream gloves and different faces for idle,
listening, thinking, and speaking.
A separate FastAPI backend currently provides deterministic mock responses.

## Current features

- Circular display geometry and clipped framebuffer rendering.
- Reusable circle and ellipse drawing.
- A clock face with twelve hour markings.
- Static arm and glove layers.
- Idle, listening, thinking, and speaking expressions.
- Eye state, bounded pupil gaze, pixelated pupils, and highlights.
- Non-blocking, deterministic-testable blink animation.
- Offline portfolio QR display with an independent decode test.
- A local FastAPI mock API with request validation and no external AI calls.

Features still planned include expressions on the board, animated arms,
in-window debug overlays, and real speech processing. Firmware in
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
- **Arrow keys** or mouse movement move the pupils; **C** centers their gaze.
- **D** toggles the debug indicator in the window title.
- The QR state automatically returns to Idle after five seconds.

The desktop currently keeps three 360 x 360 `u32` buffers: the character
background, cached QR frame, and working frame. Together they use 1,555,200
bytes (about 1.48 MiB).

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

The backend is mock-only: it does not call an AI provider, generate audio, or
save uploaded audio. Production mode requires a configured device secret for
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
main -> simulator -> character + eyes + animation + QR
                   -> geometry
                   -> event + state (shared transitions)
display (terminal path, retained for later)
backend/ (independent FastAPI mock)
```

See [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) and
[docs/PROJECT_STATUS.md](./docs/PROJECT_STATUS.md) for current details.

## Hardware

The intended target is the Waveshare ESP32-S3-Touch-LCD-1.85, SKU 28514.
The LCD firmware is described in [firmware/README.md](./firmware/README.md).
Audio and Wi-Fi have not been implemented or tested. See
[docs/HARDWARE.md](./docs/HARDWARE.md) before beginning hardware work.

## Known limitations

- The simulator's state controls are shortcuts, and the speaking mouth follows a
  fixed pattern because there is no audio yet.
- Expressions are in the simulator only; the board always shows the idle face.
- The backend is a mock. Its shared-secret authentication is a development
  boundary, not a substitute for a production device identity system.
- Microphone, speech-to-text, language-model, text-to-speech, connectivity,
  and firmware features are not implemented.
- `cargo check` and Clippy report unused-code warnings for retained modules
  and unfinished features.
# AI-Charm
