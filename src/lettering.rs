//! Letters made of round strokes, like the face, and the texts of a page.

use crate::face::{BACKGROUND, FEATURE, HIGHLIGHT};
use crate::raster::{Canvas, Rect};

/// Two lines of capital letters, filled up with spaces, and how full a bar below is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub time: [u8; 5],
    pub label: [u8; 12],
    /// From 0.0 to 1.0.
    pub bar: Option<f32>,
}

/// The size of a line. Letters are 4 units wide and 6 high.
struct Style {
    top: f32,
    unit: f32,
    /// Half of a stroke.
    radius: f32,
    gap: f32,
}

const TIME: Style = Style {
    top: 150.0,
    unit: 12.0,
    radius: 5.5,
    gap: 20.0,
};
const LABEL: Style = Style {
    top: 246.0,
    unit: 4.0,
    radius: 2.5,
    gap: 8.0,
};
const CENTER: f32 = 180.0;
const BAR: (f32, f32) = (105.0, 255.0);
const BAR_Y: f32 = 296.0;
const BAR_RADIUS: f32 = 5.0;

/// Draws what differs from `old` and returns the changed areas.
pub fn draw(canvas: &mut Canvas, old: Option<&Screen>, new: &Screen) -> [Rect; 3] {
    let time = old.map_or(&[][..], |old| &old.time);
    let label = old.map_or(&[][..], |old| &old.label);
    // Only whole pixels, so that it does not change all the time.
    let full = |screen: &Screen| {
        screen
            .bar
            .map(|part| BAR.0 + (part.clamp(0.0, 1.0) * (BAR.1 - BAR.0)) as i32 as f32)
    };
    [
        write(canvas, &TIME, time, &new.time),
        write(canvas, &LABEL, label, &new.label),
        if old.map(full) == Some(full(new)) {
            Rect::EMPTY
        } else {
            draw_bar(canvas, full(new))
        },
    ]
}

/// Leaves only the background and returns the changed areas.
pub fn erase(canvas: &mut Canvas, old: &Screen) -> [Rect; 3] {
    [
        write(canvas, &TIME, &old.time, b""),
        write(canvas, &LABEL, &old.label, b""),
        if old.bar.is_some() {
            draw_bar(canvas, None)
        } else {
            Rect::EMPTY
        },
    ]
}

/// Everything above this row is free for the face.
#[cfg(test)]
pub const TOP: i32 = 142;

fn draw_bar(canvas: &mut Canvas, full: Option<f32>) -> Rect {
    let area = Rect {
        left: (BAR.0 - BAR_RADIUS) as i32 - 1,
        top: (BAR_Y - BAR_RADIUS) as i32 - 1,
        right: (BAR.1 + BAR_RADIUS) as i32 + 1,
        bottom: (BAR_Y + BAR_RADIUS) as i32 + 1,
    };
    canvas.clear(area, BACKGROUND);
    if let Some(full) = full {
        let mut bar = |to, color| stroke(canvas, [(BAR.0, BAR_Y), (to, BAR_Y)], BAR_RADIUS, color);
        bar(BAR.1, HIGHLIGHT);
        if full > BAR.0 {
            bar(full, FEATURE);
        }
    }
    area
}

fn write(canvas: &mut Canvas, style: &Style, old: &[u8], new: &[u8]) -> Rect {
    let (old, new) = (old.trim_ascii(), new.trim_ascii());
    let mut changed = Rect::EMPTY;
    // Most of the time only one digit changes.
    let is_same_width =
        old.len() == new.len() && old.iter().zip(new).all(|(a, b)| width(*a) == width(*b));
    if !is_same_width {
        changed = letters(style, old).fold(changed, |area, (_, x)| area.union(cell(style, x, 4.0)));
        canvas.clear(changed, BACKGROUND);
    }
    for (index, (letter, x)) in letters(style, new).enumerate() {
        if is_same_width && old[index] == letter {
            continue;
        }
        let area = cell(style, x, width(letter));
        canvas.clear(area, BACKGROUND);
        changed = changed.union(area);
        for line in strokes(letter).split(' ') {
            let mut last = None;
            for point in line.as_bytes().as_chunks::<2>().0 {
                let place = |digit: u8| f32::from(digit - b'0') * style.unit;
                let point = (x + place(point[0]), style.top + place(point[1]));
                // A single point is a dot.
                let from = last.replace(point).unwrap_or(point);
                if line.len() == 2 || from != point {
                    stroke(canvas, [from, point], style.radius, FEATURE);
                }
            }
        }
    }
    changed
}

/// Every letter of a centered line with its left side.
fn letters<'a>(style: &Style, text: &'a [u8]) -> impl Iterator<Item = (u8, f32)> + 'a {
    let (unit, gap) = (style.unit, style.gap);
    let total: f32 = text.iter().map(|letter| width(*letter) * unit + gap).sum();
    let mut x = CENTER - (total - gap) / 2.0;
    text.iter().map(move |letter| {
        let left = x;
        x += width(*letter) * unit + gap;
        (*letter, left)
    })
}

/// The area of a letter. It ends before its neighbors.
fn cell(style: &Style, x: f32, width: f32) -> Rect {
    let reach = style.radius + 1.0;
    Rect {
        left: libm::floorf(x - reach) as i32,
        top: libm::floorf(style.top - reach) as i32,
        right: libm::ceilf(x + width * style.unit + reach) as i32,
        bottom: libm::ceilf(style.top + 6.0 * style.unit + reach) as i32,
    }
}

fn width(letter: u8) -> f32 {
    match letter {
        b':' | b'I' => 0.0,
        b' ' => 2.0,
        _ => 4.0,
    }
}

/// Lines through points. Each point is two digits: 0 to 4 to the right, 0 to 6 down.
#[rustfmt::skip]
fn strokes(letter: u8) -> &'static str {
    match letter {
        b'0' | b'O' => "103041453616050110",
        b'1' => "112026 1636",
        b'2' => "01103041420646",
        b'3' => "0110304142334445361605 1333",
        b'4' => "36300444",
        b'5' => "400003334445361605",
        b'6' => "4130100105163645443303",
        b'7' => "004016",
        b'8' => "103041423313020110 1304051636454433",
        b'9' => "0516364541301001021343",
        b':' => "02 04",
        b'-' => "0343",
        b'A' => "0602204246 0444",
        b'B' => "0333424130000636454433",
        b'C' => "4130100105163645",
        b'D' => "00204244260600",
        b'E' => "40000646 0333",
        b'F' => "400006 0333",
        b'G' => "41301001051636454323",
        b'H' => "0006 4046 0343",
        b'I' => "0006",
        b'J' => "4045361605",
        b'K' => "0006 400346",
        b'L' => "000646",
        b'M' => "0600234046",
        b'N' => "06004640",
        b'P' => "06003041423303",
        b'Q' => "103041453616050110 3446",
        b'R' => "06003041423303 2346",
        b'S' => "413010010213334445361605",
        b'T' => "0040 2026",
        b'U' => "000516364540",
        b'V' => "002640",
        b'W' => "0006234640",
        b'X' => "0046 4006",
        b'Y' => "002340 2326",
        b'Z' => "00400646",
        _ => "",
    }
}

/// A line with round ends.
fn stroke(canvas: &mut Canvas, mut ends: [(f32, f32); 2], radius: f32, color: u32) {
    if ends[0].0 > ends[1].0 {
        ends.swap(0, 1);
    }
    let [(x0, y0), (x1, y1)] = ends;
    let reach = |x: f32| libm::sqrtf((radius * radius - x * x).max(0.0));
    let (left, right) = (x0 - radius, x1 + radius);
    if x1 - x0 < 0.01 {
        canvas.fill_between(left, right, color, 1.0, |x| {
            (y0.min(y1) - reach(x - x0), y0.max(y1) + reach(x - x0))
        });
        return;
    }
    let slope = (y1 - y0) / (x1 - x0);
    // The edge above or below x belongs to the circle around a point this far beside it.
    let beside = radius * slope / libm::sqrtf(1.0 + slope * slope);
    let edge = |x: f32, beside: f32| {
        let center = (x + beside).clamp(x0, x1);
        (y0 + slope * (center - x0), reach(x - center))
    };
    canvas.fill_between(left, right, color, 1.0, |x| {
        let (above, below) = (edge(x, -beside), edge(x, beside));
        (above.0 - above.1, below.0 + below.1)
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIDE: usize = 360;

    fn blank() -> Vec<u32> {
        vec![BACKGROUND; SIDE * SIDE]
    }

    fn page(time: &[u8; 5], label: &[u8; 12], bar: Option<f32>) -> Screen {
        Screen {
            time: *time,
            label: *label,
            bar,
        }
    }

    #[test]
    fn a_change_looks_like_a_new_page_and_reports_every_pixel() {
        let pages = [
            page(b"--:--", b"NO TIME YET ", None),
            page(b" 9:59", b"FRI JAN 1   ", None),
            page(b"10:00", b"FRI JAN 1   ", None),
            page(b"10:01", b"WED SEP 30  ", None),
            page(b"25:00", b"TAP TO START", Some(0.0)),
            page(b"24:59", b"FOCUS       ", Some(0.1)),
            page(b"24:58", b"FOCUS       ", Some(0.101)),
            page(b"00:01", b"PAUSED      ", Some(1.0)),
            page(b" 1:11", b"MON BCGHKLQV", None),
        ];
        let mut pixels = blank();
        let mut old = None;
        for (index, new) in pages.iter().enumerate() {
            let before = pixels.clone();
            let areas = draw(&mut Canvas::new(&mut pixels, SIDE, SIDE), old, new);
            for (at, (was, is)) in before.iter().zip(&pixels).enumerate() {
                let (x, y) = ((at % SIDE) as i32, (at / SIDE) as i32);
                let is_in = |area: &Rect| {
                    (area.left..area.right).contains(&x) && (area.top..area.bottom).contains(&y)
                };
                assert!(was == is || areas.iter().any(is_in), "page {index}");
                if *is != BACKGROUND {
                    assert!(y >= TOP, "page {index} at {x}, {y}");
                    // Inside the round screen, with some space.
                    assert!((x - 180).pow(2) + (y - 180).pow(2) < 168 * 168);
                }
            }
            let mut fresh = blank();
            draw(&mut Canvas::new(&mut fresh, SIDE, SIDE), None, new);
            assert!(fresh == pixels, "page {index} has old pixels");
            let again = draw(&mut Canvas::new(&mut pixels, SIDE, SIDE), Some(new), new);
            assert!(again.iter().all(Rect::is_empty));
            old = Some(new);

            let mut canvas = Canvas::new(&mut fresh, SIDE, SIDE);
            let erased = erase(&mut canvas, new);
            assert!(fresh == blank(), "page {index} stays");
            let size = |a: &Rect| (a.right - a.left) * (a.bottom - a.top);
            assert!(erased.iter().map(size).sum::<i32>() < 37_000);
        }
    }

    #[test]
    fn a_second_costs_little() {
        let mut pixels = blank();
        let mut canvas = Canvas::new(&mut pixels, SIDE, SIDE);
        let old = page(b"24:59", b"FOCUS       ", Some(0.1));
        draw(&mut canvas, None, &old);
        let new = page(b"24:58", b"FOCUS       ", Some(0.1));
        let [time, label, bar] = draw(&mut canvas, Some(&old), &new);
        assert!(label.is_empty() && bar.is_empty());
        assert!((time.right - time.left) * (time.bottom - time.top) < 6_000);
    }

    #[test]
    fn every_letter_looks_different() {
        let mut seen: Vec<Vec<u32>> = Vec::new();
        for letter in (b'0'..=b'9').chain(b'A'..=b'Z').chain(*b":- ") {
            if letter == b'O' {
                continue; // like a zero
            }
            let mut pixels = blank();
            write(
                &mut Canvas::new(&mut pixels, SIDE, SIDE),
                &TIME,
                b"",
                &[letter],
            );
            assert!(!seen.contains(&pixels), "{}", letter as char);
            seen.push(pixels);
        }
    }
}
