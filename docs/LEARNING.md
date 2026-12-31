# Learning guide

Tick is built incrementally so each Rust module can be understood and tested
on its own. Start with `cargo test`, then read the source files in the order
below.

## Current modules

| File | Concept and implementation | Try modifying it |
|---|---|---|
| `src/event.rs` | An enum models the finite set of events. | Add a new event and test its transition. |
| `src/state.rs` | `match` implements a state machine; `&mut CharmState` lets the function update its caller's state. | Add one valid transition and an invalid-transition test. |
| `src/geometry.rs` | Squared distance tests circular bounds without a square root. | Add tests around a circle edge. |
| `src/raster.rs` | A closure gives the top and bottom of a shape, and `fill_between` measures how much of each edge pixel it covers. | Draw a triangle. |
| `src/face.rs` | An expression is a struct of numbers, so blending two structs is an animation. | Change one row of `proportions` and look at `cargo run -- --faces`. |
| `src/motion.rs` | `Animator` takes elapsed `Duration`, so animation is non-blocking and unit tests need no sleep. | Change how often Tick blinks. |
| `src/painter.rs` | Rectangles remember what was drawn, so only that is cleared. | Print how many pixels a frame changes. |
| `src/voice.rs` | `Recording` borrows fixed memory and can never outgrow it. `Playback` computes every sample from its position. | Change `RELEASE_TIME` and watch the mouth close slower. |
| `src/simulator.rs` | A flat `Vec<u32>` framebuffer is presented to `minifb`. | Change the display size and check buffer indexing. |
| `backend/app/` | FastAPI and Pydantic provide typed mock endpoints. | Add a deterministic intent and an API test. |

## Rust concepts in this project

- **Ownership:** a `Vec<u32>` owns framebuffer pixels. Functions borrow slices
  rather than taking ownership.
- **References:** `&[u32]` permits reading; `&mut [u32]` permits drawing.
  Only one mutable borrow may be active at a time.
- **Structs and methods:** `Painter` stores what is on the canvas. `impl Painter`
  defines `new`, `draw`, `erase`, and `covered`.
- **Enums and pattern matching:** `CharmState` and `CharmEvent` make state
  transitions explicit.
- **`Option` and `Result`:** `handle_event` reports handled/unhandled with a
  `bool`; the minifb window APIs use `Result`, propagated with `?`.
- **Framebuffer indexing:** row-major pixel index is `y * width + x`.
- **Coordinate geometry:** screen X increases right and Y increases down;
  circular masks use squared distance.
- **Closures:** `fill_between` takes a function that captures the shape's numbers.
- **Time:** `Instant` supplies monotonic elapsed time in the desktop app;
  animation tests provide known `Duration` values directly.

## How Tick hears and speaks

- **PCM:** sound as a row of numbers. Tick stores 16,000 per second, each a signed
  16-bit number from -32,768 to 32,767.
- **Memory:** 15 s x 16,000 samples x 2 bytes = 480,000 bytes. That is more than the
  chip's internal RAM, so a recording is in the 8 MB PSRAM.
- **I2S:** three wires. BCK ticks once per bit, LRCK says left or right, and DIN
  carries the bits.
- **DMA:** hardware that copies samples between memory and I2S while the program draws
  the face. Its small buffer must never run empty: the speaker's holds 96 ms, and the
  program refills it every 17 ms.
- **dBFS:** loudness compared with the largest number. 0 is the limit, -20 is a tenth
  of it, and a quiet room on this board is about -80.
- **Clipping:** a sound that needs larger numbers than 16 bits have. The tops are cut
  off, which crackles. Tick therefore raises a recording only until its loudest sample
  reaches -3 dBFS.
- **Moving the mouth:** 60 times per second, measure the loudness of the last 20 ms that
  were heard, follow it quickly up (30 ms) and slowly down (110 ms), and open the mouth
  that far. Deep sounds make the mouth round, bright ones wide.
- **Saving power:** the screen's light is switched 24,000 times per second. Being on for
  20% of the time looks darker and uses less.

Traits, lifetimes, generics, event queues, and HTTP/HTTPS
will be introduced when those features are implemented. They are
not prerequisites to understanding the current desktop renderer.

## Test and exercise

Run `cargo test` after a Rust change. Run the backend suite from `backend\`
with `py -m pytest -q`. A useful next exercise is to make Tick wink and
test that the other eye stays open.
