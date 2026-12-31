use core::f32::consts::PI;

const FACE_COLOR: u32 = 0x00FF_9838;
pub const OUTLINE_COLOR: u32 = 0x0033_2119;
const GLOVE_COLOR: u32 = 0x00FF_F4DE;
const FACE_RADIUS: i32 = 145;
const OUTLINE_THICKNESS: i32 = 6;

const HOUR_MARKING_COUNT: usize = 12;
const HOUR_MARKING_DISTANCE: i32 = 125;
const HOUR_MARKING_RADIUS: i32 = 4;

/// Draws the whole idle face except the eyes.
#[allow(dead_code)] // used by the firmware; the simulator draws expressions
pub fn draw_character_base(buffer: &mut [u32], width: usize, height: usize) {
    draw_character_body(buffer, width, height);
    draw_idle_brows(buffer, width, height);
    draw_smile(buffer, width, height);
}

/// Draws the parts that look the same in every expression.
pub fn draw_character_body(buffer: &mut [u32], width: usize, height: usize) {
    draw_line(
        buffer,
        width,
        height,
        (48, 238),
        (29, 219),
        4,
        OUTLINE_COLOR,
    );
    draw_line(
        buffer,
        width,
        height,
        (312, 238),
        (331, 219),
        4,
        OUTLINE_COLOR,
    );

    draw_clock_face(buffer, width, height);

    for (x, y) in [(29, 219), (331, 219)] {
        draw_circle(buffer, width, x, y, 9, OUTLINE_COLOR);
        draw_circle(buffer, width, x, y, 7, GLOVE_COLOR);
    }
}

pub fn draw_idle_brows(buffer: &mut [u32], width: usize, height: usize) {
    draw_line(
        buffer,
        width,
        height,
        (118, 125),
        (164, 121),
        3,
        OUTLINE_COLOR,
    );
    draw_line(
        buffer,
        width,
        height,
        (196, 121),
        (242, 125),
        3,
        OUTLINE_COLOR,
    );
}

pub fn draw_clock_face(buffer: &mut [u32], width: usize, height: usize) {
    if width == 0 || height == 0 {
        return;
    }

    let drawable_height = height.min(buffer.len() / width);
    let drawable_len = drawable_height * width;
    let buffer = &mut buffer[..drawable_len];
    let center_x = (width / 2) as i32;
    let center_y = (height / 2) as i32;
    let inner_radius = FACE_RADIUS - OUTLINE_THICKNESS;

    draw_circle(
        buffer,
        width,
        center_x,
        center_y,
        FACE_RADIUS,
        OUTLINE_COLOR,
    );
    draw_circle(buffer, width, center_x, center_y, inner_radius, FACE_COLOR);

    let angle_step = 2.0 * PI / HOUR_MARKING_COUNT as f32;
    for marking in 0..HOUR_MARKING_COUNT {
        let angle = -PI / 2.0 + marking as f32 * angle_step;
        let marking_x =
            center_x + libm::roundf(HOUR_MARKING_DISTANCE as f32 * libm::cosf(angle)) as i32;
        let marking_y =
            center_y + libm::roundf(HOUR_MARKING_DISTANCE as f32 * libm::sinf(angle)) as i32;

        draw_circle(
            buffer,
            width,
            marking_x,
            marking_y,
            HOUR_MARKING_RADIUS,
            OUTLINE_COLOR,
        );
    }
}

fn draw_circle(
    buffer: &mut [u32],
    width: usize,
    center_x: i32,
    center_y: i32,
    radius: i32,
    color: u32,
) {
    if width == 0 || radius < 0 {
        return;
    }

    let height = buffer.len() / width;
    let radius_squared = i64::from(radius) * i64::from(radius);

    for y in 0..height {
        let dy = y as i64 - i64::from(center_y);
        for x in 0..width {
            let dx = x as i64 - i64::from(center_x);
            if dx * dx + dy * dy <= radius_squared {
                buffer[y * width + x] = color;
            }
        }
    }
}

pub fn draw_smile(buffer: &mut [u32], width: usize, height: usize) {
    for dx in (-24..=24).step_by(2) {
        let progress = dx as f32 / 24.0;
        let y = 204 + libm::roundf(10.0 * (1.0 - progress * progress)) as i32;
        draw_line(
            buffer,
            width,
            height,
            (180 + dx, y),
            (180 + dx + 1, y),
            3,
            OUTLINE_COLOR,
        );
    }
}

pub fn draw_line(
    buffer: &mut [u32],
    width: usize,
    height: usize,
    start: (i32, i32),
    end: (i32, i32),
    thickness: i32,
    color: u32,
) {
    let (mut x, mut y) = start;
    let (end_x, end_y) = end;
    let dx = (end_x - x).abs();
    let step_x = if x < end_x { 1 } else { -1 };
    let dy = -(end_y - y).abs();
    let step_y = if y < end_y { 1 } else { -1 };
    let mut error = dx + dy;
    let radius = thickness / 2;

    loop {
        for offset_y in -radius..=radius {
            for offset_x in -radius..=radius {
                draw_pixel(buffer, width, height, x + offset_x, y + offset_y, color);
            }
        }

        if x == end_x && y == end_y {
            break;
        }

        let doubled_error = 2 * error;
        if doubled_error >= dy {
            error += dy;
            x += step_x;
        }
        if doubled_error <= dx {
            error += dx;
            y += step_y;
        }
    }
}

fn draw_pixel(buffer: &mut [u32], width: usize, height: usize, x: i32, y: i32, color: u32) {
    if width == 0 || x < 0 || y < 0 {
        return;
    }

    let drawable_height = height.min(buffer.len() / width);
    if (x as usize) < width && (y as usize) < drawable_height {
        buffer[y as usize * width + x as usize] = color;
    }
}

#[cfg(test)]
mod tests {
    use super::{FACE_COLOR, GLOVE_COLOR, OUTLINE_COLOR, draw_character_base, draw_clock_face};

    #[test]
    fn draws_face_outline_and_preserves_background() {
        let width = 360;
        let height = 360;
        let background = 0x001A_1210;
        let mut buffer = vec![background; width * height];

        draw_clock_face(&mut buffer, width, height);

        assert_eq!(buffer[180 * width + 180], FACE_COLOR);
        assert_eq!(buffer[180 * width + 320], OUTLINE_COLOR);
        assert_eq!(buffer[180 * width + 326], background);
        assert_eq!(buffer[0], background);
    }

    #[test]
    fn draws_top_hour_marking() {
        let width = 360;
        let mut buffer = vec![0; width * width];

        draw_clock_face(&mut buffer, width, width);

        assert_eq!(buffer[55 * width + 180], OUTLINE_COLOR);
    }

    #[test]
    fn centers_face_using_supplied_dimensions() {
        let width = 400;
        let height = 300;
        let mut buffer = vec![0; width * height];

        draw_clock_face(&mut buffer, width, height);

        assert_eq!(buffer[150 * width + 200], FACE_COLOR);
    }

    #[test]
    fn safely_handles_zero_dimensions_and_short_buffers() {
        let mut buffer = vec![0; 20];

        draw_clock_face(&mut buffer, 0, 10);
        draw_clock_face(&mut buffer, 10, 10);
    }

    #[test]
    fn character_base_draws_arms_gloves_brows_and_smile() {
        let width = 360;
        let height = 360;
        let background = 0x001A_1210;
        let mut buffer = vec![background; width * height];

        draw_character_base(&mut buffer, width, height);

        assert_eq!(buffer[219 * width + 29], GLOVE_COLOR);
        assert_eq!(buffer[123 * width + 141], OUTLINE_COLOR);
        assert_eq!(buffer[214 * width + 180], OUTLINE_COLOR);
        assert_eq!(buffer[0], background);
        assert_eq!(buffer[180 * width + 180], FACE_COLOR);
    }
}
