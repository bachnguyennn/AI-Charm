const EYE_WHITE: u32 = 0x00FF_F4DE;
const PUPIL_COLOR: u32 = 0x0022_1814;
const EYE_OUTLINE: u32 = 0x0033_2119;
const HIGHLIGHT_COLOR: u32 = EYE_WHITE;
const EYE_OUTLINE_THICKNESS: i32 = 2;
const PUPIL_WIDTH: i32 = 12;
const PUPIL_HEIGHT: i32 = 20;

#[derive(Debug, PartialEq)]
pub struct Eye {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub pupil_offset_x: i32,
    pub pupil_offset_y: i32,
    pub is_closed: bool,
}

impl Eye {
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
            pupil_offset_x: 0,
            pupil_offset_y: 0,
            is_closed: false,
        }
    }

    pub fn close(&mut self) {
        self.is_closed = true;
    }

    pub fn open(&mut self) {
        self.is_closed = false;
    }

    pub fn look_at(&mut self, offset_x: i32, offset_y: i32) {
        let (offset_x, offset_y) = self.clamp_gaze(offset_x, offset_y);
        self.pupil_offset_x = offset_x;
        self.pupil_offset_y = offset_y;
    }

    fn clamp_gaze(&self, offset_x: i32, offset_y: i32) -> (i32, i32) {
        if !self.pupil_fits(0.0, 0.0) {
            return (0, 0);
        }
        if self.pupil_fits(f64::from(offset_x), f64::from(offset_y)) {
            return (offset_x, offset_y);
        }

        let (mut low, mut high) = (0.0, 1.0);
        for _ in 0..32 {
            let scale = (low + high) / 2.0;
            if self.pupil_fits(f64::from(offset_x) * scale, f64::from(offset_y) * scale) {
                low = scale;
            } else {
                high = scale;
            }
        }

        let mut clamped_x = libm::round(f64::from(offset_x) * low) as i32;
        let mut clamped_y = libm::round(f64::from(offset_y) * low) as i32;
        while !self.pupil_fits(f64::from(clamped_x), f64::from(clamped_y)) {
            clamped_x -= clamped_x.signum();
            clamped_y -= clamped_y.signum();
        }
        (clamped_x, clamped_y)
    }

    pub fn reset_gaze(&mut self) {
        self.pupil_offset_x = 0;
        self.pupil_offset_y = 0;
    }

    pub fn is_open(&self) -> bool {
        !self.is_closed
    }

    fn pupil_fits(&self, offset_x: f64, offset_y: f64) -> bool {
        let radius_x = (self.width / 2 - EYE_OUTLINE_THICKNESS) as f64;
        let radius_y = (self.height / 2 - EYE_OUTLINE_THICKNESS) as f64;
        if radius_x <= 0.0 || radius_y <= 0.0 {
            return false;
        }

        for corner_x in [-1.0, 1.0] {
            for corner_y in [-1.0, 1.0] {
                let normalized_x = (offset_x + corner_x * (PUPIL_WIDTH as f64 / 2.0)) / radius_x;
                let normalized_y = (offset_y + corner_y * (PUPIL_HEIGHT as f64 / 2.0)) / radius_y;
                if normalized_x * normalized_x + normalized_y * normalized_y > 1.0 {
                    return false;
                }
            }
        }
        true
    }
}

pub fn draw_eyes(buffer: &mut [u32], width: usize, height: usize, eyes: &[Eye]) {
    for eye in eyes {
        let openness = if eye.is_open() { 1.0 } else { 0.0 };
        draw_eye(buffer, width, height, eye, openness);
    }
}

pub fn draw_eye(buffer: &mut [u32], width: usize, height: usize, eye: &Eye, openness: f32) {
    if width == 0 || height == 0 || eye.width <= 0 || eye.height <= 0 {
        return;
    }

    let outer_radius_x = eye.width / 2;
    let outer_radius_y = eye.height / 2;
    let inner_radius_x = outer_radius_x - EYE_OUTLINE_THICKNESS;
    let inner_radius_y = outer_radius_y - EYE_OUTLINE_THICKNESS;
    if inner_radius_x <= 0 || inner_radius_y <= 0 {
        return;
    }

    draw_ellipse(
        buffer,
        width,
        height,
        (eye.x, eye.y),
        (outer_radius_x, outer_radius_y),
        EYE_OUTLINE,
    );

    let openness = if eye.is_closed {
        0.0
    } else {
        openness.clamp(0.0, 1.0)
    };
    let visible_radius_y = libm::roundf(inner_radius_y as f32 * openness) as i32;
    if visible_radius_y == 0 {
        draw_rectangle(
            buffer,
            width,
            height,
            (
                i64::from(eye.x) - i64::from(inner_radius_x) + 2,
                i64::from(eye.y) - 1,
            ),
            ((inner_radius_x - 2) * 2, 2),
            EYE_OUTLINE,
        );
        return;
    }

    draw_ellipse(
        buffer,
        width,
        height,
        (eye.x, eye.y),
        (inner_radius_x, visible_radius_y),
        EYE_WHITE,
    );
    if openness < 0.65 {
        return;
    }

    let (pupil_offset_x, pupil_offset_y) = eye.clamp_gaze(eye.pupil_offset_x, eye.pupil_offset_y);
    let pupil_x = i64::from(eye.x) + i64::from(pupil_offset_x) - i64::from(PUPIL_WIDTH / 2);
    let pupil_y = i64::from(eye.y) + i64::from(pupil_offset_y) - i64::from(PUPIL_HEIGHT / 2);
    draw_rectangle(
        buffer,
        width,
        height,
        (pupil_x, pupil_y),
        (PUPIL_WIDTH, PUPIL_HEIGHT),
        PUPIL_COLOR,
    );
    draw_rectangle(
        buffer,
        width,
        height,
        (pupil_x + 2, pupil_y + 2),
        (4, 4),
        HIGHLIGHT_COLOR,
    );
}

pub fn draw_ellipse(
    buffer: &mut [u32],
    width: usize,
    height: usize,
    center: (i32, i32),
    radii: (i32, i32),
    color: u32,
) {
    let (center_x, center_y) = center;
    let (radius_x, radius_y) = radii;
    if width == 0 || radius_x <= 0 || radius_y <= 0 {
        return;
    }

    let drawable_height = height.min(buffer.len() / width);
    if drawable_height == 0 {
        return;
    }

    let left = (i64::from(center_x) - i64::from(radius_x)).max(0);
    let right = (i64::from(center_x) + i64::from(radius_x)).min(width as i64 - 1);
    let top = (i64::from(center_y) - i64::from(radius_y)).max(0);
    let bottom = (i64::from(center_y) + i64::from(radius_y)).min(drawable_height as i64 - 1);
    if left > right || top > bottom {
        return;
    }

    // Integers, because the ESP32-S3 has no hardware f64.
    // shortcut: overflows for radii above about 46,000 px, use i128 if ever needed
    let radius_x_squared = i64::from(radius_x) * i64::from(radius_x);
    let radius_y_squared = i64::from(radius_y) * i64::from(radius_y);
    let mut half_width = 0;
    for y in top..=bottom {
        let dy = y - i64::from(center_y);
        let limit = radius_x_squared * radius_y_squared - dy * dy * radius_x_squared;
        while (half_width + 1) * (half_width + 1) * radius_y_squared <= limit {
            half_width += 1;
        }
        while half_width * half_width * radius_y_squared > limit {
            half_width -= 1;
        }
        let row_left = (i64::from(center_x) - half_width).max(left);
        let row_right = (i64::from(center_x) + half_width).min(right);
        if row_left <= row_right {
            let row = y as usize * width;
            buffer[row + row_left as usize..=row + row_right as usize].fill(color);
        }
    }
}

fn draw_rectangle(
    buffer: &mut [u32],
    width: usize,
    height: usize,
    origin: (i64, i64),
    size: (i32, i32),
    color: u32,
) {
    if width == 0 {
        return;
    }

    let (x, y) = origin;
    let (rectangle_width, rectangle_height) = size;
    let drawable_height = height.min(buffer.len() / width);
    for offset_y in 0..rectangle_height.max(0) {
        for offset_x in 0..rectangle_width.max(0) {
            let pixel_x = x + i64::from(offset_x);
            let pixel_y = y + i64::from(offset_y);
            if pixel_x >= 0
                && pixel_x < width as i64
                && pixel_y >= 0
                && pixel_y < drawable_height as i64
            {
                let index = pixel_y as usize * width + pixel_x as usize;
                buffer[index] = color;
            }
        }
    }
}

pub const LEFT_EYE: Eye = Eye {
    x: 143,
    y: 155,
    width: 48,
    height: 64,
    pupil_offset_x: 0,
    pupil_offset_y: 0,
    is_closed: false,
};

pub const RIGHT_EYE: Eye = Eye {
    x: 217,
    y: 155,
    width: 48,
    height: 64,
    pupil_offset_x: 0,
    pupil_offset_y: 0,
    is_closed: false,
};

#[cfg(test)]
mod tests {
    use super::{EYE_WHITE, Eye, PUPIL_COLOR, draw_ellipse, draw_eye, draw_eyes};

    #[test]
    fn ellipses_fill_exactly_the_points_inside_the_equation() {
        const SIZE: i32 = 40;
        for center in [(20, 20), (2, 37), (-5, 20), (20, 45)] {
            for radii in [(1, 1), (9, 9), (22, 30), (24, 5), (3, 17)] {
                let mut drawn = vec![0; (SIZE * SIZE) as usize];
                draw_ellipse(&mut drawn, 40, 40, center, radii, 1);

                for y in 0..SIZE {
                    for x in 0..SIZE {
                        let (dx, dy) = (x - center.0, y - center.1);
                        let (rx, ry) = (radii.0 * radii.0, radii.1 * radii.1);
                        let inside = dx * dx * ry + dy * dy * rx <= rx * ry;
                        assert_eq!(drawn[(y * SIZE + x) as usize] == 1, inside);
                    }
                }
            }
        }
    }

    #[test]
    fn new_eye_is_open() {
        let eye = Eye::new(143, 155, 48, 64);

        assert!(eye.is_open());
        assert_eq!(eye.pupil_offset_x, 0);
        assert_eq!(eye.pupil_offset_y, 0);
    }

    #[test]
    fn closing_eye_changes_its_state() {
        let mut eye = Eye::new(143, 155, 48, 64);

        eye.close();

        assert!(!eye.is_open());
    }

    #[test]
    fn opening_closed_eye_restores_its_state() {
        let mut eye = Eye::new(143, 155, 48, 64);
        eye.close();

        eye.open();

        assert!(eye.is_open());
    }

    #[test]
    fn looking_updates_both_pupil_offsets() {
        let mut eye = Eye::new(143, 155, 48, 64);

        eye.look_at(-5, 3);

        assert_eq!(eye.pupil_offset_x, -5);
        assert_eq!(eye.pupil_offset_y, 3);
    }

    #[test]
    fn resetting_gaze_centers_both_pupil_offsets() {
        let mut eye = Eye::new(143, 155, 48, 64);
        eye.look_at(-5, 3);

        eye.reset_gaze();

        assert_eq!(eye.pupil_offset_x, 0);
        assert_eq!(eye.pupil_offset_y, 0);
    }

    #[test]
    fn look_at_keeps_pupil_inside_even_for_diagonal_extremes() {
        let mut eye = Eye::new(143, 155, 48, 64);

        eye.look_at(1000, 1000);

        assert!(eye.pupil_fits(f64::from(eye.pupil_offset_x), f64::from(eye.pupil_offset_y)));
    }

    #[test]
    fn drawing_open_and_closed_eyes_updates_the_buffer() {
        let mut buffer = vec![0x001A_1210; 100 * 100];
        let mut eye = Eye::new(50, 50, 48, 64);

        draw_eye(&mut buffer, 100, 100, &eye, 1.0);
        assert!(buffer.contains(&EYE_WHITE));
        assert!(buffer.contains(&PUPIL_COLOR));

        eye.close();
        buffer.fill(0x001A_1210);
        draw_eyes(&mut buffer, 100, 100, &[eye]);

        assert!(!buffer.contains(&PUPIL_COLOR));
    }
}
