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
| `src/character.rs` | A reusable circle primitive layers an outline, inner face, and trigonometric hour marks. | Change face radius or marker spacing. |
| `src/eyes.rs` | `Eye` groups geometry and gaze data; methods use `&mut self` for updates and `&self` for inspection. | Add an eye with different dimensions and test its pupil bound. |
| `src/animation.rs` | `BlinkAnimator` takes elapsed `Duration`, so animation is non-blocking and unit tests need no sleep. | Test openness at a quarter of the blink duration. |
| `src/simulator.rs` | A flat `Vec<u32>` framebuffer is presented to `minifb`. | Change the display size and check buffer indexing. |
| `backend/app/` | FastAPI and Pydantic provide typed mock endpoints. | Add a deterministic intent and an API test. |

## Rust concepts in this project

- **Ownership:** a `Vec<u32>` owns framebuffer pixels. Functions borrow slices
  rather than taking ownership.
- **References:** `&[u32]` permits reading; `&mut [u32]` permits drawing.
  Only one mutable borrow may be active at a time.
- **Structs and methods:** `Eye` stores related fields. `impl Eye` defines
  `new`, `close`, `open`, `look_at`, `reset_gaze`, and `is_open`.
- **Enums and pattern matching:** `CharmState` and `CharmEvent` make state
  transitions explicit.
- **`Option` and `Result`:** `handle_event` reports handled/unhandled with a
  `bool`; the minifb window APIs use `Result`, propagated with `?`.
- **Framebuffer indexing:** row-major pixel index is `y * width + x`.
- **Coordinate geometry:** screen X increases right and Y increases down;
  circular masks use squared distance.
- **Trigonometry:** clock marks use `sin` and `cos` after converting angular
  increments to radians.
- **Time:** `Instant` supplies monotonic elapsed time in the desktop app;
  animation tests provide known `Duration` values directly.

Traits, lifetimes, generics, event queues, I2S, HTTP/HTTPS, and embedded memory
constraints will be introduced when those features are implemented. They are
not prerequisites to understanding the current desktop renderer.

## Test and exercise

Run `cargo test` after a Rust change. Run the backend suite from `backend\`
with `py -m pytest -q`. A useful next exercise is to add an independent
left-eye gaze update and verify that the right eye remains centered.
