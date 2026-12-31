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
- The microphone runs only while a finger holds the screen, and never while Tick
  speaks. One recording of at most 15 seconds stays in PSRAM until it was played and
  is then erased, like the DMA buffers. Only measurements are logged, never samples.
- The mouth is worked out from the samples that leave the speaker at that moment, so
  it cannot drift away from the sound.
- Playback uses one gain for the whole recording instead of changing it all the time,
  so it adds no pumping. The limits follow the measured noise of the room. There is no
  noise gate, because no measurement or listening test has shown a need for one.
- A gap in the sound stops playback and shows the worried face. Starting again in the
  middle would click.
- `Recording` and `Playback` only know samples in memory. Speech from an AI can later
  use the same player without a change to the driver or the mouth.
- No battery pin is used until the board revision and a battery have been checked.
- Shared renderer modules use `core` and `libm` instead of `std`.
- The desktop simulator must remain independently buildable without the ESP32
  toolchain.
