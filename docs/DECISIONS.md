# Project decisions

## Desktop rendering

- Keep `minifb` and the existing `u32` framebuffer for the desktop prototype.
- The background is one flat color, so old parts of the face are cleared without
  a saved copy. Moving pixels is most of the frame time on the board, so only the
  changed parts are redrawn and sent.
- An expression is a row of numbers, not a picture. Any two can be blended, and a
  new one costs no memory for frames.
- Keep primitive drawing in Rust so rendering behavior can be unit tested
  independently of a window.

## State and animation

- Keep application state separate from animation state. Blinking changes eye
  openness; it does not create a new application state.
- `Animator` accepts caller-provided `Duration` values. The desktop uses
  `Instant`, while tests advance time deterministically without sleeping.
- A second light in Tick's eyes means that the microphone is on. It follows the
  microphone at once, without the easing of an expression change.

## Backend

- Use a standalone FastAPI mock with no API keys or provider calls for offline
  development.
- Do not claim mock transcription or synthesis is real speech processing.
- Keep model-proposed actions restricted to a server-defined allowlist.

## Hardware

- Do not add GPIO definitions or drivers for a component until its wiring is
  confirmed against official hardware documentation, as was done for the LCD.
- Keep firmware in `firmware/` as a separate Cargo project. It includes the
  renderer modules from `src/` by path, so both targets draw the same pixels.
- The microphone runs only while a finger holds the screen. Audio stays in a
  128 ms memory buffer; only measurements are logged, never samples.
- Shared renderer modules use `core` and `libm` instead of `std`.
- The desktop simulator must remain independently buildable without the ESP32
  toolchain.
