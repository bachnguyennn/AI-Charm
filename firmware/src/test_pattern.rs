//! Patterns for checking the physical screen by eye.

use crate::geometry::is_inside_display;
use crate::lcd::WIDTH;

pub const COLORS: [(&str, u32); 5] = [
    ("RED", 0x00FF_0000),
    ("GREEN", 0x0000_FF00),
    ("BLUE", 0x0000_00FF),
    ("WHITE", 0x00FF_FFFF),
    ("BLACK", 0x0000_0000),
];

/// Red block at the top, green right, blue bottom, yellow left, over a 60 px
/// grid with a white rim. Pixels outside the round screen are magenta, so any
/// visible magenta means the picture is shifted.
pub fn draw_geometry(frame: &mut [u32]) {
    for (index, pixel) in frame.iter_mut().enumerate() {
        let (x, y) = ((index % WIDTH) as i32, (index / WIDTH) as i32);
        let (dx, dy) = (x - 180, y - 180);
        *pixel = if !is_inside_display(x, y) {
            0x00FF_00FF
        } else if dx * dx + dy * dy > 176 * 176 {
            0x00FF_FFFF
        } else {
            match (dx, dy) {
                (-20..=20, -150..=-110) => 0x00FF_0000,
                (110..=150, -20..=20) => 0x0000_FF00,
                (-20..=20, 110..=150) => 0x0000_00FF,
                (-150..=-110, -20..=20) => 0x00FF_FF00,
                (0, _) | (_, 0) => 0x00FF_FFFF,
                _ if x % 60 == 0 || y % 60 == 0 => 0x0060_6060,
                _ => 0,
            }
        };
    }
}
