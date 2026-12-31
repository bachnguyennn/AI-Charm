---
name: embedded-rust-graphics
description: Rules for drawing code shared by Tick's desktop simulator and ESP32-S3 firmware. Use when writing or reviewing framebuffer, rasterizer, color conversion, or partial-redraw code in this repository.
---

# Embedded Rust graphics

Shared drawing files are in `src/` and are compiled a second time by
`firmware/src/main.rs` through `#[path]`. `docs/design/SPEC.md` has the interfaces.

## Rules

1. **`core` and `libm` only.** No `std`, `Vec`, or `Box` outside tests.
2. **`f32` or integers, never `f64`.** The ESP32-S3 emulates `f64`; ellipses drawn
   with it once cut this project to 23 fps. `libm::sinf`/`cosf` use `f64` inside.
   `libm::sqrtf`, `floorf`, and `roundf` are fine, but not once per pixel.
3. **Work in spans, not pixels.** Find where an edge crosses a row or column, then
   `fill` the inside. Never test every pixel of a bounding box.
4. **Clip once, before the loop.** Any input must be safe: off screen, negative,
   zero size, NaN, or a buffer shorter than `width * height`.
5. **Smooth edges by coverage.** Blend only edge pixels. Fully covered pixels are
   written directly, without reading the old value.
6. **Return the touched rectangle.** It must contain every changed pixel. Tests
   check this against the real buffer.
7. **No allocation per frame.** Fixed arrays, and buffers owned by the caller.

## Color

- Frames are `0x00RRGGBB`. The LCD driver converts to RGB565 (5-6-5 bits) as it
  sends. Do not draw in RGB565.
- Large flat areas must be one exact color. Close shades can merge or shift:
  compare them after rounding to 5-6-5 bits.

## Dirty areas

- Clear the old rectangle, draw, then send the union of old and new. Sending only
  the new one leaves old pixels on the panel.
- PSRAM traffic is the main cost, not math: 1.4 of 12 ms went to drawing. A
  smaller area beats a cleverer loop.
- Eyes and mouth as separate rectangles are much smaller than one around both.
- A flat background needs no saved copy: clear with the color.

## The round screen

The panel hides the corners, so the firmware does not clip to the circle. The
simulator masks them. Features must stay inside the circle by design; a test
checks it.

## Check

- `cargo test`, then build the firmware: the host accepts `std` code that the
  firmware cannot compile.
- Compare pixels before and after when a change should not alter the picture.
- Only a measurement on the board proves frame time.
