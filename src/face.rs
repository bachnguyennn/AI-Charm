//! Tick's face as numbers. An expression is a `Face`, and blending two faces
//! gives the way from one to the other.

use crate::raster::{Canvas, Rect};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Expression {
    Idle,
    Happy,
    Excited,
    Curious,
    Listening,
    Thinking,
    Speaking,
    Confused,
    Surprised,
    Sleepy,
    Sleeping,
    Error,
    Disconnected,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Eye {
    /// Center of the eye on the screen.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    /// How far both ends sit below the middle. Positive is a smiling eye,
    /// negative a closed, resting one.
    pub bend: f32,
    /// How far the right end sits below the left end.
    pub tilt: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mouth {
    /// Center of the mouth on the screen.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    /// How far both corners sit above the middle.
    pub smile: f32,
    /// Height of the opening. Zero is a closed mouth.
    pub open: f32,
    /// How far the right end sits below the left end.
    pub tilt: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Face {
    /// Left and right on the screen.
    pub eyes: [Eye; 2],
    pub mouth: Mouth,
    /// Strength of the cheeks, from 0.0 to 1.0.
    pub blush: f32,
    /// Size of a second light in the eyes. It means that the microphone is on.
    pub spark: f32,
    /// From 0.0 for the normal background to 1.0 for the sleep background.
    pub night: f32,
}

/// Colors as `0x00RRGGBB`.
pub const BACKGROUND: u32 = 0xA3E6C1;
pub const SLEEP_BACKGROUND: u32 = 0x609D89;
pub const FEATURE: u32 = 0x173B37;
const BLUSH: u32 = 0xEC8F88;
const MOUTH: u32 = 0x713F48;
const TONGUE: u32 = 0xF59D9E;
pub const HIGHLIGHT: u32 = 0xD5F5D9;

const CENTER: f32 = 180.0;
/// Thickness of the closed mouth.
const LIP: f32 = 9.0;
/// Dark rim left around the open mouth: at the corners and below.
const RIM_SIDE: f32 = 7.0;
const RIM_BOTTOM: f32 = 3.0;
/// The top lip gets thicker by this much when the mouth is open.
const RIM_TOP: f32 = 2.0;
/// From this negative smile on an open mouth is completely round.
const ROUND_SMILE: f32 = 8.0;
/// An eye is drawn as a stroke below the first height and as a drop above the second.
const STROKE_HEIGHT: f32 = 13.0;
const DROP_HEIGHT: f32 = 24.0;
/// The most a drop bends, as a part of its height.
const DROP_BEND: f32 = 0.2;
const HIGHLIGHT_SIZE: f32 = 8.0;
const SPARK_SIZE: f32 = 9.0;
/// The highlight appears between these eye heights.
const HIGHLIGHT_HEIGHTS: (f32, f32) = (30.0, 34.0);
const CHEEK_SIZE: (f32, f32) = (38.0, 18.0);
/// From this blush on the cheeks have their full size. Also their lowest opacity.
const CHEEK_FULL: f32 = 0.7;
/// From the center of an eye to the center of its cheek, outward and down.
const CHEEK_OFFSET: (f32, f32) = (36.0, 34.0);

/// The proportions of every resting face, one row per expression.
/// - Eyes: distance between the centers, height on the screen, width, height,
///   bend, how far the outer ends hang, how far both look to the right, how far
///   the right eye sits above the left one, extra height of the right eye.
/// - Mouth: right of the center, height on the screen, width, smile, tilt, open.
/// - Blush.
#[rustfmt::skip]
fn proportions(expression: Expression) -> [f32; 16] {
    use Expression::*;
    match expression {
        //                apart     y   wide   high   bend droop   look   lean    odd     x      y   wide smile   tilt   open  blush
        Idle =>          [ 132.0, 158.0,  34.0,  38.0,   7.0,   0.0,   0.0,   2.5,   0.0,   3.0, 208.0,  68.0,  15.0,  -4.0,   0.0,   0.0],
        Happy =>         [ 132.0, 148.0,  42.0,  13.0,  18.0,   0.0,   0.0,   2.5,   0.0,   3.0, 200.0,  88.0,  12.0,  -4.0,  32.0,   1.0],
        Excited =>       [ 134.0, 150.0,  38.0,  44.0,   8.0,   0.0,   0.0,   2.5,   0.0,   3.0, 202.0,  80.0,  12.0,  -4.0,  28.0,   1.0],
        Curious =>       [ 132.0, 156.0,  34.0,  36.0,   6.5,   0.0, -10.0,   5.0,   6.0, -14.0, 208.0,  42.0,   9.0,  -5.0,   0.0,   0.0],
        Listening =>     [ 132.0, 158.0,  40.0,  50.0,   8.5,   0.0,   0.0,   0.0,   0.0,   0.0, 208.0,  36.0,   9.0,   0.0,   0.0,   0.0],
        Thinking =>      [ 132.0, 148.0,  34.0,  38.0,   7.0,   0.0,  12.0,   2.5,   6.0, -16.0, 208.0,  30.0,   0.0,  -4.0,   0.0,   0.0],
        Speaking =>      [ 132.0, 158.0,  34.0,  38.0,   7.0,   0.0,   0.0,   2.5,   0.0,   3.0, 204.0,  58.0,  10.0,  -4.0,  21.0,   0.0],
        Confused =>      [ 132.0, 158.0,  34.0,  40.0,   7.0,   0.0,   0.0,   0.0, -16.0,   6.0, 210.0,  46.0,  -4.0,   9.0,   0.0,   0.0],
        Surprised =>     [ 138.0, 152.0,  36.0,  54.0,   9.0,   0.0,   0.0,   0.0,   0.0,   0.0, 208.0,  32.0,  -8.0,   0.0,  28.0,   0.0],
        Sleepy =>        [ 132.0, 166.0,  38.0,  21.0,  -2.4,   5.0,   0.0,   2.5,   0.0,   3.0, 210.0,  40.0,   4.0,  -1.0,   0.0,   0.0],
        Sleeping =>      [ 132.0, 158.0,  38.0,  10.0, -11.0,   0.0,   0.0,   2.5,   0.0,   3.0, 208.0,  44.0,  10.0,  -4.0,   0.0,   0.0],
        Error =>         [ 126.0, 162.0,  34.0,  34.0,   6.0,   8.0,   0.0,   0.0,   0.0,   0.0, 214.0,  38.0,  -9.0,   0.0,   0.0,   0.0],
        Disconnected =>  [ 132.0, 164.0,  30.0,  28.0,   5.0,   3.0, -12.0,   0.0,   0.0,  -8.0, 212.0,  28.0,  -1.0,   0.0,   0.0,   0.0],
    }
}

/// The resting face, lean included.
pub fn face(expression: Expression) -> Face {
    let [
        apart,
        eye_y,
        eye_width,
        eye_height,
        bend,
        droop,
        look,
        lean,
        odd,
        mouth_x,
        mouth_y,
        mouth_width,
        smile,
        tilt,
        open,
        blush,
    ] = proportions(expression);
    // -1 for the left eye, 1 for the right one.
    let eye = |side: f32| Eye {
        x: CENTER + look + side * apart / 2.0,
        y: eye_y - side * lean / 2.0,
        width: eye_width,
        height: eye_height + odd * side.max(0.0),
        bend,
        tilt: side * droop,
    };
    Face {
        eyes: [eye(-1.0), eye(1.0)],
        mouth: Mouth {
            x: CENTER + mouth_x,
            y: mouth_y,
            width: mouth_width,
            smile,
            open,
            tilt,
        },
        blush,
        spark: f32::from(u8::from(expression == Expression::Listening)),
        night: f32::from(u8::from(expression == Expression::Sleeping)),
    }
}

/// Draws every part over the background and returns the area of each.
pub fn draw_parts(canvas: &mut Canvas, face: &Face) -> [Rect; 5] {
    let [left_cheek, right_cheek] = draw_cheeks(canvas, face);
    let shine = shine(&face.eyes);
    let [left, right] = [0, 1].map(|index| draw_eye(canvas, &face.eyes[index], shine, face.spark));
    let mouth = draw_mouth(canvas, &face.mouth);
    [left_cheek, right_cheek, left, right, mouth]
}

/// Strength of the highlight. The shorter eye decides, so that both match.
fn shine(eyes: &[Eye; 2]) -> f32 {
    let (none, full) = HIGHLIGHT_HEIGHTS;
    ((eyes[0].height.min(eyes[1].height) - none) / (full - none)).clamp(0.0, 1.0)
}

/// Returns the touched area.
fn draw_eye(canvas: &mut Canvas, eye: &Eye, shine: f32, spark: f32) -> Rect {
    let half = eye.width / 2.0;
    let thin = 1.0 - ramp((eye.height - STROKE_HEIGHT) / (DROP_HEIGHT - STROKE_HEIGHT));
    // Between a tall eye and a bent line, the full bend would draw a pointed fin.
    let limit = (eye.height * DROP_BEND).max(0.0);
    let gentle = eye.bend.max(-limit).min(limit);
    let bend = gentle + (eye.bend - gentle) * thin;
    let curve = Curve::new(eye.x, eye.y, eye.width, bend, eye.tilt);
    let edges = |x: f32| {
        if thin >= 1.0 {
            return curve.stroke(x, eye.height);
        }
        let (middle, reach) = (
            curve.at(x - eye.x),
            eye.height / 2.0 * plump((x - eye.x) / half),
        );
        let drop = (middle - reach, middle + reach);
        if thin <= 0.0 {
            return drop;
        }
        let stroke = curve.stroke(x, eye.height);
        (
            drop.0 + (stroke.0 - drop.0) * thin,
            drop.1 + (stroke.1 - drop.1) * thin,
        )
    };
    let (left, right) = (eye.x - half, eye.x + half);
    let touched = canvas.fill_between(left, right, FEATURE, 1.0, edges);
    if touched.is_empty() {
        return touched;
    }

    let lights = [
        (-0.17, HIGHLIGHT_SIZE, shine),
        (0.17, SPARK_SIZE * spark, 1.0),
    ];
    for (offset, size, alpha) in lights {
        let dot = size / 2.0;
        let (x, y) = (eye.x + eye.width * offset, eye.y + eye.height * offset);
        let (left, right) = ((x - dot).max(left), (x + dot).min(right));
        // Stays 2 px inside the eye.
        canvas.fill_between(left, right, HIGHLIGHT, alpha, |at| {
            let (top, bottom) = edges(at);
            let reach = dot * arc((at - x) / dot);
            ((y - reach).max(top + 2.0), (y + reach).min(bottom - 2.0))
        });
    }
    touched
}

/// Returns the touched area.
fn draw_mouth(canvas: &mut Canvas, mouth: &Mouth) -> Rect {
    let half = mouth.width / 2.0;
    let curve = Curve::new(mouth.x, mouth.y, mouth.width, -mouth.smile, mouth.tilt);
    let open = mouth.open.max(0.0);
    // An open mouth with corners that hang turns into a round "o".
    let round = (-mouth.smile / ROUND_SMILE).clamp(0.0, 1.0) * (open / LIP).min(1.0);
    let middle = mouth.y + open / 2.0;
    let shape = |(top, bottom): (f32, f32), u: f32, reach: f32| {
        let reach = reach * arc(u);
        (
            top + (middle - reach - top) * round,
            bottom + (middle + reach - bottom) * round,
        )
    };
    let (left, right) = (mouth.x - half, mouth.x + half);
    let touched = canvas.fill_between(left, right, FEATURE, 1.0, |x| {
        let (top, bottom) = curve.stroke(x, LIP);
        if open == 0.0 {
            return (top, bottom);
        }
        let u = (x - mouth.x) / half;
        shape((top, bottom + open * plump(u)), u, (open + LIP) / 2.0)
    });

    let depth = open - RIM_BOTTOM;
    let half = half - RIM_SIDE;
    if depth <= 0.0 || half <= 0.0 {
        return touched;
    }
    let inside = |x: f32| {
        let top = curve.at(x - mouth.x) + RIM_TOP;
        let u = (x - mouth.x) / half;
        shape((top, top + depth * plump(u)), u, depth / 2.0)
    };
    let (left, right) = (mouth.x - half, mouth.x + half);
    canvas.fill_between(left, right, MOUTH, 1.0, inside);
    canvas.fill_between(left, right, TONGUE, 1.0, |x| {
        let u = (x - mouth.x) / half;
        let (top, bottom) = inside(x);
        let tongue = mouth.y + RIM_TOP + depth * (0.55 + 0.35 * u * u);
        (tongue.max(top), bottom)
    });
    touched
}

/// Returns the touched area of each cheek.
fn draw_cheeks(canvas: &mut Canvas, face: &Face) -> [Rect; 2] {
    // Cheeks grow in: faint blush would look gray on mint.
    let size = (face.blush / CHEEK_FULL).clamp(0.0, 1.0);
    let alpha = CHEEK_FULL + (1.0 - CHEEK_FULL) * face.blush;
    let (width, height) = (CHEEK_SIZE.0 * size, CHEEK_SIZE.1 * size);
    let y = (face.eyes[0].y + face.eyes[1].y) / 2.0 + CHEEK_OFFSET.1;
    [(0, -1.0), (1, 1.0)].map(|(index, side)| {
        let x = face.eyes[index].x + side * CHEEK_OFFSET.0;
        let (left, right) = (x - width / 2.0, x + width / 2.0);
        canvas.fill_between(left, right, BLUSH, alpha, |at| {
            let reach = height / 2.0 * arc((at - x) / (width / 2.0));
            (y - reach, y + reach)
        })
    })
}

/// The bent middle line of an eye or of the mouth.
struct Curve {
    x: f32,
    y: f32,
    half: f32,
    /// Height below `y` is `square * dx * dx + slope * dx`.
    square: f32,
    slope: f32,
}

impl Curve {
    fn new(x: f32, y: f32, width: f32, bend: f32, tilt: f32) -> Curve {
        let half = width / 2.0;
        Curve {
            x,
            y,
            half,
            square: bend / (half * half),
            slope: tilt / width,
        }
    }

    fn at(&self, dx: f32) -> f32 {
        self.y + (self.square * dx + self.slope) * dx
    }

    /// Top and bottom at `x` of a line of even thickness with round ends: the
    /// area a disc covers when its center moves along the curve.
    fn stroke(&self, x: f32, thickness: f32) -> (f32, f32) {
        let radius = (thickness / 2.0).min(self.half).max(0.0);
        let end = self.half - radius;
        let dx = x - self.x;
        // The edge is an extreme over all disc centers, so a rough center is
        // enough. That saves the exact square roots.
        let edge = |side: f32| {
            let mut center = dx;
            for _ in 0..3 {
                let slope = 2.0 * self.square * center + self.slope;
                let sine = (slope / (1.0 + 0.414 * slope.abs())).clamp(-1.0, 1.0);
                center = (dx + side * radius * sine).max(-end).min(end);
            }
            let away = dx - center;
            self.at(center) + side * libm::sqrtf((radius * radius - away * away).max(0.0))
        };
        (edge(-1.0), edge(1.0))
    }
}

/// Height of the unit circle at `u`.
fn arc(u: f32) -> f32 {
    libm::sqrtf((1.0 - u * u).max(0.0))
}

/// Like `arc` with fuller shoulders, so that a bent eye gets no pointed top
/// and an open mouth no pointed bottom.
fn plump(u: f32) -> f32 {
    let square = u * u;
    libm::sqrtf((1.0 - square * (0.7 + 0.3 * square)).max(0.0))
}

/// 0 to 1 with a soft start and end.
fn ramp(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::studio::EXPRESSIONS;

    const SIZE: usize = 360;
    /// Draws on a cleared canvas and returns the pixels and the drawing result.
    fn paint<T>(color: u32, draw: impl Fn(&mut Canvas) -> T) -> (Vec<u32>, T) {
        let mut pixels = vec![color; SIZE * SIZE];
        let result = draw(&mut Canvas::new(&mut pixels, SIZE, SIZE));
        (pixels, result)
    }

    /// Positions of the pixels that differ from `color`.
    fn changed(pixels: &[u32], color: u32) -> Vec<(i32, i32)> {
        let place = |index: usize| ((index % SIZE) as i32, (index / SIZE) as i32);
        let differs = pixels.iter().enumerate().filter(|(_, p)| **p != color);
        differs.map(|(index, _)| place(index)).collect()
    }

    fn assert_inside_the_circle(face: &Face, name: &str) {
        let (pixels, _) = paint(BACKGROUND, |canvas| draw_parts(canvas, face));
        let places = changed(&pixels, BACKGROUND);
        assert!(places.len() > 700, "{name} is nearly empty");
        for (x, y) in places {
            let (dx, dy) = (x as f32 + 0.5 - CENTER, y as f32 + 0.5 - CENTER);
            assert!(dx * dx + dy * dy < 165.0 * 165.0, "{name} at {x},{y}");
        }
    }

    fn numbers(face: &Face) -> [f32; 21] {
        let ([a, b], m) = (face.eyes, face.mouth);
        [
            a.x, a.y, a.width, a.height, a.bend, a.tilt, b.x, b.y, b.width, b.height, b.bend,
            b.tilt, m.x, m.y, m.width, m.smile, m.open, m.tilt, face.blush, face.spark, face.night,
        ]
    }

    fn from_numbers(n: [f32; 21]) -> Face {
        let eye = |at: usize| Eye {
            x: n[at],
            y: n[at + 1],
            width: n[at + 2],
            height: n[at + 3],
            bend: n[at + 4],
            tilt: n[at + 5],
        };
        Face {
            eyes: [eye(0), eye(6)],
            mouth: Mouth {
                x: n[12],
                y: n[13],
                width: n[14],
                smile: n[15],
                open: n[16],
                tilt: n[17],
            },
            blush: n[18],
            spark: n[19],
            night: n[20],
        }
    }

    #[test]
    fn resting_faces_stay_inside_the_circle_and_differ() {
        let mut seen: Vec<Vec<u32>> = Vec::new();
        for (expression, name) in EXPRESSIONS {
            let face = face(expression);
            assert_inside_the_circle(&face, name);
            let (pixels, _) = paint(BACKGROUND, |canvas| draw_parts(canvas, &face));
            assert!(!seen.contains(&pixels), "{name}");
            seen.push(pixels);
        }
    }

    #[test]
    fn parts_do_not_overlap_and_report_every_changed_pixel() {
        for (expression, name) in EXPRESSIONS {
            let face = face(expression);
            let shine = shine(&face.eyes);
            let eye = |index: usize| {
                paint(0, |canvas| {
                    let eye = draw_eye(canvas, &face.eyes[index], shine, face.spark);
                    [eye, Rect::EMPTY]
                })
            };
            let mouth = paint(0, |canvas| [draw_mouth(canvas, &face.mouth), Rect::EMPTY]);
            let cheeks = paint(0, |canvas| draw_cheeks(canvas, &face));
            let mut used = vec![false; SIZE * SIZE];
            for (pixels, areas) in [eye(0), eye(1), mouth, cheeks] {
                for (x, y) in changed(&pixels, 0) {
                    let inside =
                        |a: &Rect| (a.left..a.right).contains(&x) && (a.top..a.bottom).contains(&y);
                    assert!(areas.iter().any(inside), "{name}");
                    let place = &mut used[y as usize * SIZE + x as usize];
                    assert!(!*place, "{name} overlaps at {x},{y}");
                    *place = true;
                }
            }
        }
    }

    #[test]
    fn listening_is_level_wide_eyed_and_clearly_not_idle() {
        let idle = face(Expression::Idle);
        let listening = face(Expression::Listening);
        let [left, right] = listening.eyes;
        let mirrored = Eye {
            x: 2.0 * CENTER - right.x,
            tilt: -right.tilt,
            ..right
        };
        assert_eq!(left, mirrored);
        assert_eq!((listening.mouth.x, listening.mouth.tilt), (CENTER, 0.0));
        assert_eq!(shine(&listening.eyes), 1.0);
        assert!(left.height >= idle.eyes[0].height + 6.0);
        assert!(listening.mouth.width <= idle.mouth.width * 0.6);
        for (expression, _) in EXPRESSIONS {
            let has_spark = face(expression).spark > 0.0;
            assert_eq!(has_spark, expression == Expression::Listening);
        }
    }

    #[test]
    fn blends_of_any_two_expressions_stay_whole() {
        for (index, (from, from_name)) in EXPRESSIONS.into_iter().enumerate() {
            for (to, to_name) in &EXPRESSIONS[index + 1..] {
                let (a, b) = (numbers(&face(from)), numbers(&face(*to)));
                for step in 1..4 {
                    let t = step as f32 / 4.0;
                    let blend = core::array::from_fn(|i| a[i] + (b[i] - a[i]) * t);
                    let name = format!("{from_name} {to_name} {t}");
                    assert_inside_the_circle(&from_numbers(blend), &name);
                }
            }
        }
    }

    #[test]
    fn a_closing_eye_and_an_opening_mouth_change_without_a_pop() {
        // Total color, in pixels of the feature color.
        let ink = |pixels: Vec<u32>| {
            pixels.iter().map(|p| p >> 8 & 0xFF).sum::<u32>() as f32 / (FEATURE >> 8 & 0xFF) as f32
        };
        let idle = face(Expression::Idle).eyes[0];
        let mut before: Option<f32> = None;
        for step in 0..=100 {
            let left = 1.0 - step as f32 / 100.0 * (1.0 - 7.0 / idle.height);
            let eye = Eye {
                height: idle.height * left,
                bend: idle.bend * left,
                ..idle
            };
            let area = ink(paint(0, |canvas| draw_eye(canvas, &eye, 0.0, 0.0)).0);
            assert!(before.is_none_or(|before| (area - before).abs() < 16.0));
            before = Some(area);
        }
        let mut mouth = face(Expression::Speaking).mouth;
        let mut before: Option<f32> = None;
        for step in 0..=100 {
            mouth.open = step as f32 / 4.0;
            let area = ink(paint(0, |canvas| draw_mouth(canvas, &mouth)).0);
            assert!(before.is_none_or(|before| (area - before).abs() < 30.0));
            before = Some(area);
        }
    }

    #[test]
    fn a_steep_stroke_keeps_its_thickness() {
        // The arch of Happy. Its true area is length times thickness.
        let eye = face(Expression::Happy).eyes[0];
        let curve = Curve::new(0.0, 0.0, eye.width, eye.bend, 0.0);
        let radius = eye.height / 2.0;
        let end = eye.width / 2.0 - radius;
        for step in -10..=10 {
            let x = end * step as f32 / 10.0;
            let slope = 2.0 * curve.square * x;
            // The point on the outer edge that belongs to the center at `x`.
            let scale = radius / libm::sqrtf(1.0 + slope * slope);
            let (top, _) = curve.stroke(x + slope * scale, eye.height);
            assert!((top - (curve.at(x) - scale)).abs() < 0.3);
        }
    }

    #[test]
    fn an_eye_without_a_size_draws_nothing() {
        let eye = face(Expression::Idle).eyes[0];
        for size in [0.0, -9.0, f32::NAN] {
            for eye in [
                Eye { width: size, ..eye },
                Eye {
                    height: size,
                    ..eye
                },
            ] {
                let (pixels, touched) = paint(0, |canvas| draw_eye(canvas, &eye, 1.0, 1.0));
                assert!(touched.is_empty() && changed(&pixels, 0).is_empty());
            }
        }
    }

    #[test]
    fn odd_numbers_do_not_panic() {
        let bad = [0.0, -9.0, 0.001, 1e30, f32::INFINITY, f32::NAN];
        for value in bad {
            let normal = numbers(&face(Expression::Happy));
            for index in 0..normal.len() {
                let mut numbers = normal;
                numbers[index] = value;
                paint(0, |canvas| draw_parts(canvas, &from_numbers(numbers)));
            }
            paint(0, |canvas| draw_parts(canvas, &from_numbers([value; 21])));
        }
    }
}
