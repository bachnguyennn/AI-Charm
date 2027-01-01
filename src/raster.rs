//! Smooth filled shapes on a `0x00RRGGBB` framebuffer.

/// Samples of the shape per pixel column.
const STRIPS: usize = 4;

/// Half open: `right` and `bottom` are outside.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const EMPTY: Rect = Rect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };

    pub fn is_empty(&self) -> bool {
        self.left >= self.right || self.top >= self.bottom
    }

    /// The smallest rectangle around both. An empty one adds nothing.
    pub fn union(self, other: Rect) -> Rect {
        if self.is_empty() {
            return other;
        }
        if other.is_empty() {
            return self;
        }
        Rect {
            left: self.left.min(other.left),
            top: self.top.min(other.top),
            right: self.right.max(other.right),
            bottom: self.bottom.max(other.bottom),
        }
    }
}

pub struct Canvas<'a> {
    pixels: &'a mut [u32],
    width: usize,
    height: usize,
    /// Shapes are this much larger, and then moved right and down.
    scale: f32,
    moved: (f32, f32),
}

impl Canvas<'_> {
    /// If `pixels` is too short, only the complete rows are used.
    pub fn new(pixels: &mut [u32], width: usize, height: usize) -> Canvas<'_> {
        let height = height.min(pixels.len().checked_div(width).unwrap_or(0));
        Canvas {
            pixels,
            width: if height == 0 { 0 } else { width },
            height,
            scale: 1.0,
            moved: (0.0, 0.0),
        }
    }

    /// The same pixels, but shapes appear in another size and place. `clear` and every
    /// returned area stay in pixels.
    pub fn scaled(&mut self, scale: f32, moved: (f32, f32)) -> Canvas<'_> {
        Canvas {
            pixels: self.pixels,
            width: self.width,
            height: self.height,
            scale,
            moved,
        }
    }

    pub fn clear(&mut self, area: Rect, color: u32) {
        let clip = |value: i32, limit: usize| (value.max(0) as usize).min(limit);
        let (left, right) = (clip(area.left, self.width), clip(area.right, self.width));
        if left < right {
            for row in clip(area.top, self.height)..clip(area.bottom, self.height) {
                let start = row * self.width;
                self.pixels[start + left..start + right].fill(color);
            }
        }
    }

    /// Fills between `span(x) = (top, bottom)` for x from `left` to `right`.
    /// Coordinates are continuous: pixel n covers n..n + 1. Returns the touched
    /// area. `span` is only called with x between `left` and `right`.
    pub fn fill_between(
        &mut self,
        left: f32,
        right: f32,
        color: u32,
        alpha: f32,
        span: impl Fn(f32) -> (f32, f32),
    ) -> Rect {
        let mut touched = Rect::EMPTY;
        let (scale, (right_by, down_by)) = (self.scale, self.moved);
        let (first, last, back) = (left, right, 1.0 / scale);
        let span = |x: f32| {
            // Rounding must not leave the shape.
            let (top, bottom) = span(((x - right_by) * back).max(first).min(last));
            (top * scale + down_by, bottom * scale + down_by)
        };
        let (left, right) = (left * scale + right_by, right * scale + right_by);
        let limit = self.width as f32;
        let (left, right) = (left.clamp(0.0, limit), right.clamp(0.0, limit));
        // Also false for NaN, which `clamp` keeps.
        if left < right && alpha > 0.0 {
            let opacity = alpha.min(1.0) * 256.0;
            for column in left as usize..libm::ceilf(right) as usize {
                let filled = self.fill_column(column, left, right, color, opacity, &span);
                touched = touched.union(filled);
            }
        }
        touched
    }

    fn fill_column(
        &mut self,
        column: usize,
        left: f32,
        right: f32,
        color: u32,
        opacity: f32,
        span: &impl Fn(f32) -> (f32, f32),
    ) -> Rect {
        let limit = self.height as f32;
        // (top, bottom, width). A strip outside the shape keeps width 0.
        let mut strips = [(0.0, 0.0, 0.0); STRIPS];
        let (mut highest_top, mut lowest_top) = (limit, 0.0_f32);
        let (mut highest_bottom, mut lowest_bottom) = (limit, 0.0_f32);
        let mut covered_width = 0.0;
        for (index, strip) in strips.iter_mut().enumerate() {
            let start = column as f32 + index as f32 / STRIPS as f32;
            let end = (start + 1.0 / STRIPS as f32).min(right);
            let start = start.max(left);
            if start >= end {
                continue;
            }
            let (top, bottom) = span((start + end) * 0.5);
            let (top, bottom) = (top.clamp(0.0, limit), bottom.clamp(0.0, limit));
            if top < bottom {
                *strip = (top, bottom, end - start);
                covered_width += end - start;
                highest_top = highest_top.min(top);
                lowest_top = lowest_top.max(top);
                highest_bottom = highest_bottom.min(bottom);
                lowest_bottom = lowest_bottom.max(bottom);
            }
        }
        if covered_width == 0.0 {
            return Rect::EMPTY;
        }

        let (first, last) = (highest_top as usize, libm::ceilf(lowest_bottom) as usize);
        // Between these rows every strip covers the full pixel height.
        let solid_first = libm::ceilf(lowest_top) as usize;
        let solid_last = (highest_bottom as usize).max(solid_first);

        for row in (first..solid_first).chain(solid_last..last) {
            let y = row as f32;
            let mut coverage = 0.0;
            for (top, bottom, width) in strips {
                let below_top = (y + 1.0 - top).clamp(0.0, 1.0);
                let above_bottom = (bottom - y).clamp(0.0, 1.0);
                coverage += width * (below_top + above_bottom - 1.0);
            }
            let amount = (coverage * opacity + 0.5) as u32;
            blend(&mut self.pixels[row * self.width + column], color, amount);
        }
        let amount = (covered_width * opacity + 0.5) as u32;
        for row in solid_first..solid_last {
            blend(&mut self.pixels[row * self.width + column], color, amount);
        }

        Rect {
            left: column as i32,
            top: first as i32,
            right: column as i32 + 1,
            bottom: last as i32,
        }
    }
}

/// Mixes `color` into `pixel`. An `amount` of 256 is all `color`.
fn blend(pixel: &mut u32, color: u32, amount: u32) {
    if amount >= 256 {
        *pixel = color;
        return;
    }
    // Red and blue share one multiplication: 8 free bits above each hold the product.
    let mix = |mask: u32, half: u32, shift: u32| {
        let new = (color >> shift & mask) * amount;
        let old = (*pixel >> shift & mask) * (256 - amount);
        ((new + old + half) >> 8 & mask) << shift
    };
    *pixel = mix(0xFF00FF, 0x800080, 0) | mix(0xFF, 0x80, 8);
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: usize = 64;
    const INK: u32 = 0x173B37;
    const PAPER: u32 = 0xA3E6C1;

    fn ellipse(x: f32, y: f32, rx: f32, ry: f32) -> impl Fn(f32) -> (f32, f32) {
        move |at| {
            let u = (at - x) / rx;
            let half = ry * libm::sqrtf(1.0 - u * u);
            (y - half, y + half)
        }
    }

    fn draw(
        left: f32,
        right: f32,
        color: u32,
        paper: u32,
        span: impl Fn(f32) -> (f32, f32),
    ) -> (Vec<u32>, Rect) {
        let mut pixels = vec![paper; SIZE * SIZE];
        let touched =
            Canvas::new(&mut pixels, SIZE, SIZE).fill_between(left, right, color, 1.0, span);
        (pixels, touched)
    }

    #[test]
    fn a_scaled_shape_is_the_same_shape_elsewhere() {
        let mut pixels = vec![PAPER; SIZE * SIZE];
        let mut canvas = Canvas::new(&mut pixels, SIZE, SIZE);
        let mut small = canvas.scaled(0.5, (10.0, 20.0));
        let area = small.fill_between(20.0, 60.0, INK, 1.0, ellipse(40.0, 30.0, 20.0, 10.0));
        let (expected, same) = draw(20.0, 40.0, INK, PAPER, ellipse(30.0, 35.0, 10.0, 5.0));
        assert!(pixels == expected);
        assert_eq!(area, same);
    }

    #[test]
    fn whole_pixels_get_the_exact_color() {
        let (pixels, touched) = draw(10.0, 20.0, INK, PAPER, |_| (5.0, 9.0));
        let expected = Rect {
            left: 10,
            top: 5,
            right: 20,
            bottom: 9,
        };
        assert_eq!(touched, expected);
        for (index, &pixel) in pixels.iter().enumerate() {
            let inside = (10..20).contains(&(index % SIZE)) && (5..9).contains(&(index / SIZE));
            assert_eq!(pixel, if inside { INK } else { PAPER });
        }
    }

    #[test]
    fn partly_covered_pixels_blend() {
        let (pixels, _) = draw(10.5, 12.0, 0xFFFFFF, 0, |_| (5.5, 7.0));
        assert_eq!(pixels[5 * SIZE + 11], 0x808080);
        assert_eq!(pixels[6 * SIZE + 10], 0x808080);
        assert_eq!(pixels[5 * SIZE + 10], 0x404040);
        assert_eq!(pixels[6 * SIZE + 11], 0xFFFFFF);
    }

    #[test]
    fn blending_is_exact_at_the_ends_and_keeps_channels_apart() {
        for (color, old) in [(0xFFFFFF, 0), (0, 0xFFFFFF), (0xFF00FF, 0x00FF00)] {
            for amount in 0..=256 {
                let mut pixel = old;
                blend(&mut pixel, color, amount);
                for shift in [0, 8, 16] {
                    let (new, old) = (color >> shift & 0xFF, old >> shift & 0xFF);
                    let expected = (new * amount + old * (256 - amount) + 128) / 256;
                    assert_eq!(pixel >> shift & 0xFF, expected);
                }
                assert_eq!(pixel >> 24, 0);
            }
        }
    }

    #[test]
    fn coverage_matches_the_area() {
        let area = |pixels: Vec<u32>| pixels.iter().sum::<u32>() as f32 / 255.0;
        let close = |found: f32, exact: f32| assert!((found / exact - 1.0).abs() < 0.01);

        let shape = ellipse(30.3, 31.7, 11.0, 15.0);
        close(
            area(draw(19.3, 41.3, 0xFF, 0, shape).0),
            core::f32::consts::PI * 165.0,
        );
        let slanted = |x: f32| (3.2 + 0.7 * x, 13.9 + 0.7 * x);
        close(area(draw(8.3, 48.6, 0xFF, 0, slanted).0), 40.3 * 10.7);
    }

    #[test]
    fn mirrored_shapes_give_mirrored_pixels() {
        // Tilted, so that neither mirror image equals the shape itself.
        let shape = |x: f32| (10.3 + 0.4 * x, 21.6 + 0.6 * x);
        let end = SIZE as f32;
        let (plain, _) = draw(7.3, 40.8, 0xFF, 0, shape);
        let (across, _) = draw(end - 40.8, end - 7.3, 0xFF, 0, |x| shape(end - x));
        let (down, _) = draw(7.3, 40.8, 0xFF, 0, |x| {
            let (top, bottom) = shape(x);
            (end - bottom, end - top)
        });
        for y in 0..SIZE {
            for x in 0..SIZE {
                let pixel = plain[y * SIZE + x];
                // Float rounding may move a blend by one step.
                assert!(pixel.abs_diff(across[y * SIZE + SIZE - 1 - x]) <= 1);
                assert!(pixel.abs_diff(down[(SIZE - 1 - y) * SIZE + x]) <= 1);
            }
        }
    }

    #[test]
    fn touched_area_contains_every_changed_pixel() {
        for step in 0..2000 {
            let x = (step * 37 % 900) as f32 / 10.0 - 13.0;
            let y = (step * 53 % 900) as f32 / 10.0 - 13.0;
            let rx = 0.1 + (step % 23) as f32 * 0.9;
            let ry = 0.1 + (step % 19) as f32 * 1.1;
            let (pixels, touched) = draw(x - rx, x + rx, INK, PAPER, ellipse(x, y, rx, ry));
            for (index, &pixel) in pixels.iter().enumerate() {
                let (column, row) = ((index % SIZE) as i32, (index / SIZE) as i32);
                let inside = (touched.left..touched.right).contains(&column)
                    && (touched.top..touched.bottom).contains(&row);
                assert!(inside || pixel == PAPER, "step {step} at {column},{row}");
            }
            assert!(touched.left >= 0 && touched.right <= SIZE as i32);
            assert!(touched.top >= 0 && touched.bottom <= SIZE as i32);
        }
    }

    #[test]
    fn hostile_input_is_safe() {
        const BAD: [f32; 7] = [
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            1e30,
            -1e30,
            -5.0,
            70.0,
        ];
        let calls = core::cell::Cell::new(0);
        for a in BAD {
            for b in BAD {
                // Only a real range around the screen may draw.
                let draws = a < 0.0 && b > 0.0;
                calls.set(0);
                let (pixels, touched) = draw(a, b, INK, PAPER, |_| {
                    calls.set(calls.get() + 1);
                    (1.0, 2.0)
                });
                assert!(calls.get() <= SIZE * STRIPS);
                assert_eq!(touched.is_empty(), !draws);
                assert_eq!(pixels.contains(&INK), draws);

                let (pixels, touched) = draw(1.0, 2.0, INK, PAPER, |_| (a, b));
                assert_eq!(touched.is_empty(), !draws);
                assert_eq!(pixels.contains(&INK), draws);
            }
        }
        for (length, width, height) in [(0, 9, 9), (20, 9, 9), (20, 0, 9), (20, 9, 0)] {
            let mut pixels = vec![PAPER; length];
            let mut canvas = Canvas::new(&mut pixels, width, height);
            canvas.fill_between(-9.0, 99.0, INK, 1.0, |_| (-9.0, 99.0));
            canvas.clear(
                Rect {
                    left: i32::MIN,
                    top: i32::MIN,
                    right: i32::MAX,
                    bottom: i32::MAX,
                },
                INK,
            );
        }
        let mut pixels = [PAPER; 4];
        let touched = Canvas::new(&mut pixels, usize::MAX, usize::MAX).fill_between(
            0.0,
            f32::MAX,
            INK,
            1.0,
            |_| (0.0, 9.0),
        );
        assert!(touched.is_empty());
        assert_eq!(pixels, [PAPER; 4]);
    }

    #[test]
    fn invisible_alpha_changes_nothing() {
        let mut pixels = vec![PAPER; SIZE * SIZE];
        for alpha in [0.0, -1.0, f32::NAN] {
            let touched =
                Canvas::new(&mut pixels, SIZE, SIZE)
                    .fill_between(3.5, 30.5, INK, alpha, |_| (3.5, 30.5));
            assert!(touched.is_empty());
        }
        assert!(pixels.iter().all(|&pixel| pixel == PAPER));
    }

    #[test]
    fn clear_is_clipped() {
        let mut pixels = vec![PAPER; SIZE * SIZE];
        let mut canvas = Canvas::new(&mut pixels, SIZE, SIZE);
        let area = |left, top, right, bottom| Rect {
            left,
            top,
            right,
            bottom,
        };
        canvas.clear(area(-5, -5, 2, 3), INK);
        canvas.clear(area(62, 60, 900, 900), INK);
        canvas.clear(area(30, 30, 20, 40), INK);
        canvas.clear(area(80, 0, 90, 64), INK);
        for (index, &pixel) in pixels.iter().enumerate() {
            let (x, y) = (index % SIZE, index / SIZE);
            let inside = (x < 2 && y < 3) || (x >= 62 && y >= 60);
            assert_eq!(pixel == INK, inside, "{x},{y}");
        }
    }

    #[test]
    fn union_ignores_empty_areas() {
        let area = Rect {
            left: 3,
            top: 4,
            right: 5,
            bottom: 6,
        };
        assert_eq!(area.union(Rect::EMPTY), area);
        assert_eq!(Rect::EMPTY.union(area), area);
        let other = Rect {
            left: 1,
            top: 5,
            right: 4,
            bottom: 9,
        };
        let both = Rect {
            left: 1,
            top: 4,
            right: 5,
            bottom: 9,
        };
        assert_eq!(area.union(other), both);
    }
}
