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

Traits, lifetimes, generics, event queues, I2S, HTTP/HTTPS, and embedded memory
constraints will be introduced when those features are implemented. They are
not prerequisites to understanding the current desktop renderer.

## Test and exercise

Run `cargo test` after a Rust change. Run the backend suite from `backend\`
with `py -m pytest -q`. A useful next exercise is to make Tick wink and
test that the other eye stays open.
