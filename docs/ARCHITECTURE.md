# Architecture

The current application is a single Rust binary with modules kept separate
for progressive reuse. `minifb` and the Python backend are desktop-only.

```text
main.rs (--terminal selects the retained terminal path)
  `- simulator.rs
       |- geometry.rs       circular display mask
       |- character.rs      clock disk, markings, arms, brows, smile
       |- eyes.rs           Eye data, gaze bounds, eye layers
       |- qr.rs             offline portfolio QR generation and rendering
       |- animation.rs      time-based blink openness
       `- event.rs + state.rs   simulator state transitions
  event.rs + state.rs + display.rs
       terminal path selected with --terminal

backend/
  FastAPI mock, independent from Rust and hardware
```

## Rendering flow

1. `simulator` allocates a 360 x 360 `u32` base frame and builds the dark
   circular display mask.
2. `character::draw_character_body` draws the clock face, outline, hour
   markings, arms, and gloves.
3. Each frame copies the static base into a reusable working buffer.
4. The portfolio QR is generated once at startup and cached as a frame.
   Entering `ShowingQR` selects that frame instead of the character scene.
5. `BlinkAnimator` derives eye openness from elapsed monotonic time; keyboard
   and mouse input can also update gaze and state transitions.
6. `expression::draw_expression` draws the brows and mouth for the current state,
   then calls `eyes::draw_eye`, which draws eye outline, cream white, bounded pixel pupil, and
   highlight; the simulator submits the buffer through minifb.

There are three persistent 360 x 360 `u32` buffers: the character background,
cached QR frame, and working frame. Each is 518,400 bytes, for 1,555,200 bytes
total. The frame copy does not allocate per frame.

## Module responsibilities

- `main.rs`: module declarations; currently launches the graphical simulator.
- `simulator.rs`: window lifecycle, static frame setup, render loop, keyboard
  and mouse controls, state shortcuts, and title-based debug status.
- `geometry.rs`: 360 x 360 circular-display point test.
- `character.rs`: static character layers and reusable circle/line primitives.
- `expression.rs`: brows, mouth, and eyes for each state, over the character body.
- `eyes.rs`: eye state/methods, gaze clamping, ellipse and pixel-layer drawing.
- `qr.rs`: offline QR encoder, quiet-zone renderer, and portfolio URL setting.
- `animation.rs`: blink schedule and openness curve; callers provide elapsed
  `Duration`, which makes tests deterministic.
- `audio.rs`: loudness, noise floor, and voice level for the firmware; built here
  only for tests.
- `gesture.rs`: double-tap and hold detection for the firmware; built here only for tests.
- `event.rs`, `state.rs`, `display.rs`: shared event enum, state transitions,
  and terminal display path.
- `sprite.rs`: previous pixel-sprite renderer; not used by the current
  clock-face scene.
- `backend/`: Python API with deterministic mock responses, bounded audio
  handling, and optional production shared-secret authentication; no Rust HTTP
  client is connected yet.

## Boundaries

The simulator currently communicates state and debug information in its
window title and face; it does not yet draw an in-window debug overlay. The backend is not part of the simulator's runtime dependency.
Hardware drivers live in `firmware/`. Networking, speaker output, and cloud
services must remain isolated from the desktop renderer and are not implemented.
