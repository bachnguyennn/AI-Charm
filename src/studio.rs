//! Developer tools: a window that previews every expression, and an exporter for
//! pictures and videos. Both draw with the same code as the board.

use crate::face::{Expression, Face, face};
use crate::lettering::Screen;
use crate::motion::{Animator, Input};
use crate::painter::Painter;
use crate::raster::{Canvas, Rect};
use crate::simulator::{direction, made_up_voice, show};
use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};
use std::fs::{self, File};
use std::io::{self, BufWriter, Write};
use std::path::Path;
use std::time::{Duration, Instant};

const SIZE: usize = 360;
const SEED: u32 = 0x5449_434B;
const OUTSIDE: u32 = 0x0018_1818;
const VIDEO_FPS: u32 = 20;

pub const EXPRESSIONS: [(Expression, &str); 13] = [
    (Expression::Idle, "idle"),
    (Expression::Happy, "happy"),
    (Expression::Excited, "excited"),
    (Expression::Curious, "curious"),
    (Expression::Listening, "listening"),
    (Expression::Thinking, "thinking"),
    (Expression::Speaking, "speaking"),
    (Expression::Confused, "confused"),
    (Expression::Surprised, "surprised"),
    (Expression::Sleepy, "sleepy"),
    (Expression::Sleeping, "sleeping"),
    (Expression::Error, "error"),
    (Expression::Disconnected, "disconnected"),
];

const PAGES: [(&str, Expression, Screen); 4] = [
    (
        "clock",
        Expression::Idle,
        Screen {
            time: *b"10:28",
            label: *b"WED SEP 30  ",
            bar: None,
        },
    ),
    (
        "ready",
        Expression::Idle,
        Screen {
            time: *b"25:00",
            label: *b"TAP TO START",
            bar: Some(0.0),
        },
    ),
    (
        "focus",
        Expression::Idle,
        Screen {
            time: *b"17:36",
            label: *b"FOCUS       ",
            bar: Some(0.3),
        },
    ),
    (
        "no-server",
        Expression::Disconnected,
        Screen {
            time: *b" NO  ",
            label: *b"SERVER      ",
            bar: None,
        },
    ),
];

/// The exported videos: what they show, and for how many seconds.
const VIDEOS: [(&str, &[(Expression, f32)]); 2] = [
    (
        "conversation",
        &[
            (Expression::Idle, 5.0),
            (Expression::Listening, 3.5),
            (Expression::Thinking, 3.0),
            (Expression::Speaking, 3.5),
            (Expression::Happy, 1.5),
            (Expression::Idle, 2.0),
        ],
    ),
    (
        "moods",
        &[
            (Expression::Excited, 2.0),
            (Expression::Curious, 2.0),
            (Expression::Confused, 2.0),
            (Expression::Surprised, 1.5),
            (Expression::Error, 2.0),
            (Expression::Disconnected, 3.5),
            (Expression::Sleepy, 2.5),
            (Expression::Sleeping, 3.0),
            (Expression::Idle, 2.5),
        ],
    ),
];

/// Shows the face in a window and prints the controls.
pub fn run_preview() -> Result<(), Box<dyn std::error::Error>> {
    println!(
        "Left/Right expression | hold Space or the mouse to add a voice | A animation on/off\n\
         move the mouse with it held to lead the eyes | S screenshot"
    );
    let mut window = Window::new("Tick faces", SIZE, SIZE, WindowOptions::default())?;
    window.set_target_fps(60);
    let mut frame = vec![0; SIZE * SIZE];
    let mut shown = vec![OUTSIDE; SIZE * SIZE];
    let mut painter = Painter::new(&mut Canvas::new(&mut frame, SIZE, SIZE));
    let (mut current, mut animated) = (0, true);
    let mut animator = Animator::new(SEED);
    let start = Instant::now();

    while window.is_open() && !window.is_key_down(Key::Escape) {
        if window.is_key_pressed(Key::Right, KeyRepeat::Yes) {
            current = (current + 1) % EXPRESSIONS.len();
        }
        if window.is_key_pressed(Key::Left, KeyRepeat::Yes) {
            current = (current + EXPRESSIONS.len() - 1) % EXPRESSIONS.len();
        }
        animated ^= window.is_key_pressed(Key::A, KeyRepeat::No);

        let now = start.elapsed();
        let (expression, name) = EXPRESSIONS[current];
        let look = window
            .get_mouse_pos(MouseMode::Clamp)
            .filter(|_| window.get_mouse_down(MouseButton::Left))
            .map(direction);
        let heard = look.is_some() || window.is_key_down(Key::Space);
        let (voice, round) = if heard || expression == Expression::Speaking {
            made_up_voice(now)
        } else {
            (0.0, 0.0)
        };
        let moving = animator.update(
            now,
            expression,
            Input {
                voice,
                round,
                microphone: expression == Expression::Listening,
                look,
            },
        );
        let face = if animated { moving } else { face(expression) };
        painter.draw(&mut Canvas::new(&mut frame, SIZE, SIZE), &face);
        show(&frame, &mut shown);
        if window.is_key_pressed(Key::S, KeyRepeat::No) {
            let file = format!("tick-{name}-{}.bmp", now.as_millis());
            save_bmp(Path::new(&file), &shown)?;
            println!("Saved {file}");
        }
        window.set_title(&format!("Tick - {name}"));
        window.update_with_buffer(&shown, SIZE, SIZE)?;
    }
    Ok(())
}

/// Saves a still of every expression, and the frames of each video, for
/// `tools/contact_sheet.py`.
pub fn export(folder: &Path) -> io::Result<()> {
    fs::create_dir_all(folder)?;
    let mut shown = vec![OUTSIDE; SIZE * SIZE];
    for (expression, name) in EXPRESSIONS {
        show(&still(&face(expression)), &mut shown);
        save_bmp(&folder.join(format!("{name}.bmp")), &shown)?;
    }

    for (name, expression, screen) in PAGES {
        let mut frame = vec![0; SIZE * SIZE];
        let mut canvas = Canvas::new(&mut frame, SIZE, SIZE);
        let mut painter = Painter::new(&mut canvas);
        painter.draw_page(&mut canvas, &face(expression), &screen);
        show(&frame, &mut shown);
        save_bmp(&folder.join(format!("page-{name}.bmp")), &shown)?;
    }

    for (name, scenes) in VIDEOS {
        let mut video = BufWriter::new(File::create(folder.join(format!("{name}.rgb")))?);
        let mut frame = vec![0; SIZE * SIZE];
        let mut painter = Painter::new(&mut Canvas::new(&mut frame, SIZE, SIZE));
        let mut animator = Animator::new(SEED);
        let mut count = 0;
        let mut end = 0.0;
        for &(expression, seconds) in scenes {
            end += seconds;
            while count as f32 / 60.0 < end {
                // Runs at 60 fps like the board and keeps every third frame.
                let now = Duration::from_secs(1) * count / 60;
                let (voice, round) = made_up_voice(now);
                let input = Input {
                    voice,
                    round,
                    microphone: expression == Expression::Listening,
                    look: None,
                };
                let face = animator.update(now, expression, input);
                painter.draw(&mut Canvas::new(&mut frame, SIZE, SIZE), &face);
                if count % (60 / VIDEO_FPS) == 0 {
                    show(&frame, &mut shown);
                    for pixel in &shown {
                        video.write_all(&pixel.to_be_bytes()[1..])?;
                    }
                }
                count += 1;
            }
        }
        video.flush()?;
    }
    Ok(())
}

/// Draws until nothing changes, because the sleep color needs several frames.
fn still(face: &Face) -> Vec<u32> {
    let mut frame = vec![0; SIZE * SIZE];
    let mut canvas = Canvas::new(&mut frame, SIZE, SIZE);
    let mut painter = Painter::new(&mut canvas);
    while !painter.draw(&mut canvas, face).iter().all(Rect::is_empty) {}
    frame
}

fn save_bmp(path: &Path, pixels: &[u32]) -> io::Result<()> {
    const HEADER: u32 = 54;
    let bytes = HEADER + (pixels.len() * 4) as u32;
    let mut file = BufWriter::new(File::create(path)?);
    file.write_all(b"BM")?;
    // File size, reserved, pixel offset, header size, width, negative height
    // for top to bottom, one plane with 32 bits, then unused fields.
    let height = (SIZE as u32).wrapping_neg();
    for value in [bytes, 0, HEADER, 40, SIZE as u32, height, 32 << 16 | 1] {
        file.write_all(&value.to_le_bytes())?;
    }
    file.write_all(&[0; 24])?;
    for pixel in pixels {
        file.write_all(&pixel.to_le_bytes())?;
    }
    file.flush()
}
