# Tick face: shared design specification

Every agent reads this first. `PRODUCT.md` says what Tick is. This file says how
the face is built and who owns which file. Only the lead edits this file.

## Status

The owner chose concept B, Playful. It has 13 expressions and is the only face in
`src/face.rs`; the other concepts remain in `sheets/concepts.png`.
The board is flashed only after the owner approves the screenshots.

## Fixed facts

- Screen 360 x 360, round, center (180, 180), visible radius 180. Keep features
  within 165 px of the center.
- One pixel is about 0.13 mm. A 3 px detail is 0.4 mm and barely visible.
- `u32` pixels, `0x00RRGGBB`, row by row. The panel shows RGB565.
- Frame limit 16.67 ms. The current firmware uses 12.0 ms at rest and 14.8 ms at
  most for a 197 x 128 area, mostly moving pixels through PSRAM.
- `core` and `libm` only in shared files. `f32` has hardware support, `f64` does
  not. `libm::sinf` and `cosf` use `f64` inside, so avoid them per frame.
- No heap, no new dependencies.

## Palette

| Role | Color |
|---|---|
| Background | `#A3E6C1` |
| Features | `#173B37` |
| Blush | `#EC8F88` (was `#F2A69C`, see `identity.md`) |
| Mouth inside | `#713F48` |
| Tongue | `#F59D9E` |
| Sleep background | `#609D89` |
| Highlight | `#D5F5D9` |

## Starting proportions

From the brief. The current ones are in `src/face.rs`.

Eye separation 105-140, eye width 14-24, eye height 20-32, eye center y 145-165,
mouth width 60-95, mouth y 200-225. Starting points, not limits.

## How a face is built

A face is a small struct of `f32` numbers. Blending two faces number by number
gives every transition, so any two expressions must blend without breaking.

- **One primitive.** Every shape is the area between a top curve and a bottom
  curve over a range of x (`Canvas::fill_between`), with smooth edges.
- **Eye.** A rounded shape with `width` and `height`, moved along `bend * u * u`,
  where `u` goes from -1 to 1. A tall shape with no bend is an open eye. A flat
  one with bend is a closed or a smiling eye. A blink only changes numbers.
- **Mouth.** A stroke bent by `smile`. `open` lowers the bottom edge and shows the
  inside and tongue.
- **Speaking.** `motion::Input` brings the loudness (`voice`) and how dark the
  sound is (`round`), both from 0 to 1 and already smoothed. Loudness opens the
  mouth, and 0 closes it to a small smile. From a moderate loudness on, dark sounds
  narrow it to an "o". Only loud speech lifts the face, by 3 px at most. Made-up
  speech exists only in the desktop tools.
- **Dirty areas.** Each part returns the rectangle it touched. The next frame
  clears old rectangles to the background and sends old and new areas only.

## Modules and owners

| File | Owner | Contents |
|---|---|---|
| `docs/design/identity.md` | Creative Director | Character, palette check, concept briefs |
| `src/raster.rs` | Rust Graphics Engineer | `Rect`, `Canvas` |
| `src/face.rs` | Character Designer | Shapes, expressions, concepts, drawing |
| `src/motion.rs` | Animation Engineer | `Animator` |
| `src/painter.rs` | Lead | Partial redraws, sleep color, areas to send |
| `docs/design/performance.md` | Performance Engineer | Budget and limits |
| `src/studio.rs`, `src/main.rs`, `tools/` | Lead | Preview window, screenshots, sheets |
| `docs/design/review-*.md` | Visual QA | Findings; never edits code |

Edit only files you own. Ask the lead for changes elsewhere.

## Interfaces

```rust
// raster.rs
pub struct Rect { pub left: i32, pub top: i32, pub right: i32, pub bottom: i32 } // half open
impl Rect { pub const EMPTY: Rect; pub fn is_empty(&self) -> bool; pub fn union(self, other: Rect) -> Rect; }
pub struct Canvas<'a> { /* pixels, width, height */ }
impl Canvas<'_> {
    pub fn new(pixels: &mut [u32], width: usize, height: usize) -> Canvas<'_>;
    pub fn clear(&mut self, area: Rect, color: u32);
    /// Fills between `span(x) = (top, bottom)` for x from `left` to `right`.
    /// Coordinates are continuous: pixel n covers n..n + 1. Returns the touched area.
    pub fn fill_between(&mut self, left: f32, right: f32, color: u32, alpha: f32,
                        span: impl Fn(f32) -> (f32, f32)) -> Rect;
}
```

`Painter::draw` redraws a `Face` and returns the changed areas; `outgoing` removes
empty and doubled ones. The second light in the eyes (`Face::spark`) is reserved
for "the microphone is on".
