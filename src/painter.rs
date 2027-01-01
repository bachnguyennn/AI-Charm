//! Repaints only what changed, because writing and sending pixels is most of
//! the work in a frame on the board.

use crate::face::{BACKGROUND, FEATURE, Face, SLEEP_BACKGROUND, draw_parts};
use crate::lettering::{self, Screen};
use crate::raster::{Canvas, Rect};

/// Width and height of the round screen.
const SIZE: i32 = 360;
/// The sleep color comes down like an eyelid, at most this many rows per frame.
/// Fading the whole screen instead would take three frames for each step.
const MAX_ROWS: i32 = 40;

/// The areas to send to the screen. Some can be empty.
pub type Areas = [Rect; 10];

/// The size and the place of the face above the texts of a page.
const SMALL: (f32, (f32, f32)) = (0.55, (81.0, -17.0));

/// A small mark above the face for the connection. Its shape tells the state, not only
/// its color.
#[derive(Clone, Copy, PartialEq, Default)]
#[allow(dead_code)] // only the firmware has a connection
pub enum Mark {
    /// Tick does not use a network.
    #[default]
    Hidden,
    /// An empty ring.
    Offline,
    /// Three small dots.
    Connecting,
    /// One full dot.
    Ready,
}
const MARK: (f32, f32) = (180.0, 40.0);

/// The areas worth sending: not empty and not inside another one. Their edges move
/// out to even positions, because only those were tested with the panel.
#[allow(dead_code)] // only the firmware sends areas
pub fn outgoing(areas: &[Rect]) -> impl Iterator<Item = Rect> + '_ {
    let even = |area: &Rect| Rect {
        left: area.left & !1,
        top: area.top & !1,
        right: (area.right + 1) & !1,
        bottom: (area.bottom + 1) & !1,
    };
    areas.iter().enumerate().filter_map(move |(index, area)| {
        let is_empty = area.is_empty();
        let area = even(area);
        let covered = areas.iter().enumerate().any(|(other_index, other)| {
            let is_empty = other.is_empty();
            let other = even(other);
            let contains = !is_empty && other.union(area) == other;
            contains && (other != area || other_index < index)
        });
        (!is_empty && !covered).then_some(area)
    })
}

/// Remembers what is on the canvas. Everything must be drawn through it.
pub struct Painter {
    pub mark: Mark,
    drawn_mark: Mark,
    /// The parts of the face and the mark.
    parts: [Rect; 6],
    /// Rows above this one have the sleep color.
    lid: i32,
    face: Option<Face>,
    /// The texts below a small face.
    screen: Option<Screen>,
}

impl Painter {
    /// Starts with an empty background on the whole canvas.
    pub fn new(canvas: &mut Canvas) -> Self {
        canvas.clear(rows(0, SIZE), BACKGROUND);
        Self {
            mark: Mark::Hidden,
            drawn_mark: Mark::Hidden,
            parts: [Rect::EMPTY; 6],
            lid: 0,
            face: None,
            screen: None,
        }
    }

    pub fn draw(&mut self, canvas: &mut Canvas, face: &Face) -> Areas {
        if self.screen.is_some() {
            // The next frame draws, because both together take too long.
            return self.erase(canvas);
        }
        self.draw_face(canvas, face, (1.0, (0.0, 0.0)))
    }

    /// Draws the face small and without a mark, and `screen` below it. The sleep color
    /// would cost too much here, so the background stays.
    pub fn draw_page(&mut self, canvas: &mut Canvas, face: &Face, screen: &Screen) -> Areas {
        if self.screen.is_none() && self.face.is_some() {
            return self.erase(canvas);
        }
        let mark = core::mem::replace(&mut self.mark, Mark::Hidden);
        let mut areas = self.draw_face(
            canvas,
            &Face {
                night: 0.0,
                ..*face
            },
            SMALL,
        );
        self.mark = mark;
        let texts = lettering::draw(canvas, self.screen.as_ref(), screen);
        areas[7..].copy_from_slice(&texts);
        self.screen = Some(*screen);
        areas
    }

    fn draw_face(
        &mut self,
        canvas: &mut Canvas,
        face: &Face,
        (scale, moved): (f32, (f32, f32)),
    ) -> Areas {
        let target = ((face.night * SIZE as f32) as i32).clamp(0, SIZE);
        let lid = self.lid + (target - self.lid).clamp(-MAX_ROWS, MAX_ROWS);
        if lid == self.lid && self.face == Some(*face) && self.mark == self.drawn_mark {
            return [Rect::EMPTY; 10];
        }
        let mut areas = self.clear(canvas, lid);
        self.face = Some(*face);
        self.drawn_mark = self.mark;
        // All parts, because clearing one can cut into its neighbor.
        let mark = draw_mark(canvas, self.mark, lid);
        let [a, b, c, d, e] = draw_parts(&mut canvas.scaled(scale, moved), face);
        self.parts = [a, b, c, d, e, mark];
        for (area, part) in areas.iter_mut().zip(self.parts) {
            *area = area.union(part);
        }
        areas
    }

    /// Leaves only the background, so that another picture can be shown.
    pub fn erase(&mut self, canvas: &mut Canvas) -> Areas {
        let mut areas = self.clear(canvas, 0);
        if let Some(screen) = self.screen.take() {
            areas[7..].copy_from_slice(&lettering::erase(canvas, &screen));
        }
        self.parts = [Rect::EMPTY; 6];
        self.face = None;
        areas
    }

    /// Tells that something else was drawn on `area` after `erase`. The next
    /// `draw` removes it.
    pub fn covered(&mut self, area: Rect) {
        self.parts[0] = area;
    }

    /// Moves the lid and clears the old parts.
    fn clear(&mut self, canvas: &mut Canvas, lid: i32) -> Areas {
        let moved = rows(self.lid.min(lid), self.lid.max(lid));
        self.lid = lid;
        let [a, b, c, d, e, f] = self.parts;
        let none = Rect::EMPTY;
        let areas = [a, b, c, d, e, f, moved, none, none, none];
        for area in areas {
            let above = Rect {
                bottom: area.bottom.min(lid),
                ..area
            };
            let below = Rect {
                top: area.top.max(lid),
                ..area
            };
            canvas.clear(above, SLEEP_BACKGROUND);
            canvas.clear(below, BACKGROUND);
        }
        areas
    }
}

/// Returns the touched area.
fn draw_mark(canvas: &mut Canvas, mark: Mark, lid: i32) -> Rect {
    let (x, y) = MARK;
    let mut dot = |x: f32, radius: f32, color| {
        canvas.fill_between(x - radius, x + radius, color, 1.0, |at| {
            let reach = libm::sqrtf((radius * radius - (at - x) * (at - x)).max(0.0));
            (y - reach, y + reach)
        })
    };
    match mark {
        Mark::Hidden => Rect::EMPTY,
        Mark::Ready => dot(x, 5.0, FEATURE),
        Mark::Connecting => [x - 12.0, x, x + 12.0]
            .into_iter()
            .fold(Rect::EMPTY, |area, x| area.union(dot(x, 3.0, FEATURE))),
        Mark::Offline => {
            let is_dark = lid as f32 > y;
            let area = dot(x, 7.0, FEATURE);
            dot(
                x,
                4.0,
                if is_dark {
                    SLEEP_BACKGROUND
                } else {
                    BACKGROUND
                },
            );
            area
        }
    }
}

fn rows(top: i32, bottom: i32) -> Rect {
    Rect {
        left: 0,
        top,
        right: SIZE,
        bottom,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::face::Expression;
    use crate::motion::{Animator, Input};
    use crate::studio::EXPRESSIONS;
    use core::time::Duration;

    const SIDE: usize = SIZE as usize;
    const MARKS: [Mark; 4] = [Mark::Hidden, Mark::Offline, Mark::Connecting, Mark::Ready];

    fn blank() -> Vec<u32> {
        vec![0; SIDE * SIDE]
    }

    /// Every expression after every other one, changed after 0.1 to 1 second,
    /// with a voice and a moving finger.
    fn story(mut frame: impl FnMut(&Face)) {
        let mut animator = Animator::new(1);
        let mut now = 0;
        for (from, _) in EXPRESSIONS {
            for (index, (to, _)) in EXPRESSIONS.into_iter().enumerate() {
                for expression in [from, to] {
                    for _ in 0..6 + index * 4 {
                        let turn = (now as f32 / 300.0).sin();
                        let input = Input {
                            voice: turn.abs(),
                            round: 0.5 + turn / 2.0,
                            microphone: expression == Expression::Listening,
                            look: (index % 3 == 0).then_some((turn, -turn)),
                        };
                        frame(&animator.update(Duration::from_millis(now), expression, input));
                        now += 16;
                    }
                }
            }
        }
    }

    #[test]
    fn a_repaint_leaves_nothing_behind_and_reports_every_change() {
        let mut pixels = blank();
        let mut painter = Painter::new(&mut Canvas::new(&mut pixels, SIDE, SIDE));
        // What the screen shows when it gets only the reported areas.
        let mut screen = pixels.clone();
        let (mut count, mut lid, mut highest) = (0, 0, 0);
        story(|face| {
            painter.mark = MARKS[count / 50 % 4];
            let areas = painter.draw(&mut Canvas::new(&mut pixels, SIDE, SIDE), face);
            for area in outgoing(&areas) {
                for y in area.top as usize..area.bottom as usize {
                    let row = y * SIDE + area.left as usize..y * SIDE + area.right as usize;
                    screen[row.clone()].copy_from_slice(&pixels[row]);
                }
            }
            count += 1;
            assert!(screen == pixels, "frame {count} was not sent completely");
            let target = (face.night * 360.0) as i32;
            lid += (target - lid).clamp(-40, 40);
            highest = highest.max(lid);
            if count % 7 == 0 {
                let mut fresh = blank();
                let mut canvas = Canvas::new(&mut fresh, SIDE, SIDE);
                canvas.clear(rows(0, SIZE), BACKGROUND);
                canvas.clear(rows(0, lid), SLEEP_BACKGROUND);
                draw_mark(&mut canvas, MARKS[(count - 1) / 50 % 4], lid);
                draw_parts(&mut canvas, face);
                assert!(fresh == pixels, "frame {count} has old pixels");
            }
        });
        assert!(
            highest > 300 && lid < highest,
            "the story never slept and woke"
        );
    }

    #[test]
    fn frames_stay_inside_the_pixel_budget() {
        // Limits from docs/design/performance.md.
        let mut pixels = blank();
        let mut canvas = Canvas::new(&mut pixels, SIDE, SIDE);
        let mut painter = Painter::new(&mut canvas);
        let mut most = 0;
        painter.mark = Mark::Offline;
        story(|face| {
            let areas = painter.draw(&mut canvas, face);
            let size = |a: &Rect| (a.right - a.left).max(0) * (a.bottom - a.top).max(0);
            most = most.max(outgoing(&areas).map(|area| size(&area)).sum());
        });
        println!("largest frame: {most} pixels");
        assert!(most <= 25_000, "{most}");
    }

    #[test]
    fn the_marks_differ_in_shape_and_stay_clear_of_the_face() {
        let mut seen: Vec<Vec<u32>> = Vec::new();
        for mark in MARKS {
            let mut pixels = blank();
            let mut canvas = Canvas::new(&mut pixels, SIDE, SIDE);
            canvas.clear(rows(0, SIZE), BACKGROUND);
            let area = draw_mark(&mut canvas, mark, 0);
            assert!(area.is_empty() || (area.top > 25 && area.bottom < 60));
            assert!(!seen.contains(&pixels));
            seen.push(pixels);
        }
        story(|face| {
            for eye in &face.eyes {
                assert!(eye.y - eye.height / 2.0 > 60.0);
            }
        });
    }

    #[test]
    fn pages_and_faces_replace_each_other_completely() {
        let page = |time: &[u8; 5]| Screen {
            time: *time,
            label: *b"FRI JAN 1   ",
            bar: Some(0.5),
        };
        let pages = [page(b" 9:59"), page(b"10:00")];
        let mut pixels = blank();
        let mut painter = Painter::new(&mut Canvas::new(&mut pixels, SIDE, SIDE));
        painter.mark = Mark::Ready;
        let mut screen = pixels.clone();
        let (mut count, mut most) = (0, 0);
        story(|face| {
            // 60 frames of a page, 40 of the large face, and a code in between.
            let shown = (count % 100 < 60).then(|| &pages[count / 30 % 2]);
            let canvas = &mut Canvas::new(&mut pixels, SIDE, SIDE);
            let areas = match shown {
                Some(page) => painter.draw_page(canvas, face, page),
                None => painter.draw(canvas, face),
            };
            for area in outgoing(&areas) {
                for y in area.top as usize..area.bottom as usize {
                    let row = y * SIDE + area.left as usize..y * SIDE + area.right as usize;
                    screen[row.clone()].copy_from_slice(&pixels[row]);
                }
            }
            assert!(screen == pixels, "frame {count} was not sent completely");
            // The first frame after a change only erases.
            if let (Some(page), Some(_)) = (shown, &painter.screen) {
                let small = &painter.parts;
                assert!(
                    small
                        .iter()
                        .all(|part| part.is_empty()
                            || (part.top > 12 && part.bottom < lettering::TOP)),
                    "{small:?}"
                );
                let size = |a: Rect| (a.right - a.left) * (a.bottom - a.top);
                if count % 30 > 0 && count % 100 > 1 && count % 130 > 0 {
                    most = most.max(outgoing(&areas).map(size).sum());
                }
                if count % 7 == 0 {
                    let mut fresh = blank();
                    let mut canvas = Canvas::new(&mut fresh, SIDE, SIDE);
                    let mut painter = Painter::new(&mut canvas);
                    painter.draw_page(&mut canvas, face, page);
                    assert!(fresh == pixels, "frame {count} has old pixels");
                }
            }
            count += 1;
            if count % 130 == 0 {
                let canvas = &mut Canvas::new(&mut pixels, SIDE, SIDE);
                painter.erase(canvas);
                assert!(pixels.iter().all(|pixel| *pixel == BACKGROUND));
                screen.fill(BACKGROUND);
            }
        });
        // The usual frame of a page, without the one that changes the minute.
        assert!(most <= 12_000, "{most}");
    }

    #[test]
    fn a_new_mark_alone_is_drawn() {
        let mut pixels = blank();
        let mut canvas = Canvas::new(&mut pixels, SIDE, SIDE);
        let mut painter = Painter::new(&mut canvas);
        let face = crate::face::face(crate::face::Expression::Idle);
        painter.draw(&mut canvas, &face);
        painter.mark = Mark::Ready;
        assert!(!painter.draw(&mut canvas, &face)[5].is_empty());
        painter.mark = Mark::Hidden;
        assert!(!painter.draw(&mut canvas, &face)[5].is_empty());
        assert!(painter.draw(&mut canvas, &face)[5].is_empty());
    }

    #[test]
    fn empty_and_covered_areas_are_not_sent() {
        let rect = |left, top, right, bottom| Rect {
            left,
            top,
            right,
            bottom,
        };
        // An empty row range at an odd place must not grow or hide another area.
        let areas = [
            rows(101, 101),
            rect(10, 100, 20, 102),
            rect(11, 101, 19, 102),
        ];
        let sent: Vec<_> = outgoing(&areas).collect();
        assert_eq!(sent, [rect(10, 100, 20, 102)]);
    }

    #[test]
    fn an_unchanged_face_costs_nothing() {
        let mut pixels = blank();
        let mut canvas = Canvas::new(&mut pixels, SIDE, SIDE);
        let mut painter = Painter::new(&mut canvas);
        let face = crate::face::face(crate::face::Expression::Idle);
        assert!(
            painter
                .draw(&mut canvas, &face)
                .iter()
                .any(|a| !a.is_empty())
        );
        assert!(painter.draw(&mut canvas, &face).iter().all(Rect::is_empty));
    }

    #[test]
    fn another_picture_can_replace_the_face_and_disappears_again() {
        let picture = Rect {
            left: 57,
            top: 57,
            right: 303,
            bottom: 303,
        };
        let mut pixels = blank();
        let mut painter = Painter::new(&mut Canvas::new(&mut pixels, SIDE, SIDE));
        let background = pixels.clone();
        let sleeping = crate::face::face(crate::face::Expression::Sleeping);
        for _ in 0..20 {
            painter.draw(&mut Canvas::new(&mut pixels, SIDE, SIDE), &sleeping);
        }
        assert_eq!(pixels[0], SLEEP_BACKGROUND);
        assert_eq!(pixels[SIDE * SIDE - 1], SLEEP_BACKGROUND);
        let areas = painter.erase(&mut Canvas::new(&mut pixels, SIDE, SIDE));
        assert!(pixels == background);
        // The background covers all parts, so nothing is sent twice.
        assert_eq!(outgoing(&areas).collect::<Vec<_>>(), [rows(0, SIZE)]);

        Canvas::new(&mut pixels, SIDE, SIDE).clear(picture, 0xFFFFFF);
        painter.covered(picture);
        let idle = crate::face::face(crate::face::Expression::Idle);
        let areas = painter.draw(&mut Canvas::new(&mut pixels, SIDE, SIDE), &idle);
        assert!(!pixels.contains(&0xFFFFFF));
        assert_eq!(areas[0].union(picture), areas[0]);
    }
}
