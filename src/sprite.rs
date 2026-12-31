const SPRITE: [[u8; 16]; 16] = [
    [0; 16],
    [0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0, 0],
    [0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0],
    [0, 0, 1, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 1, 0, 0],
    [0, 0, 1, 1, 1, 0, 0, 1, 1, 0, 0, 1, 1, 1, 0, 0],
    [0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0],
    [0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0],
    [0, 0, 1, 1, 1, 0, 0, 0, 0, 0, 0, 1, 1, 1, 0, 0],
    [0, 0, 1, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1, 1, 0, 0],
    [0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0],
    [0, 0, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 0, 0, 0],
    [0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0],
    [0, 0, 0, 0, 1, 1, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0],
];

const MINT_GREEN: u32 = 0x007F_FFD4;

pub fn draw_sprite(
    buffer: &mut [u32],
    screen_width: usize,
    start_x: usize,
    start_y: usize,
    scale: usize,
) {
    if screen_width == 0 || scale == 0 {
        return;
    }

    let screen_height = buffer.len() / screen_width;

    for (sprite_y, row) in SPRITE.iter().enumerate() {
        let Some(y_offset) = sprite_y.checked_mul(scale) else {
            break;
        };
        let Some(top) = start_y.checked_add(y_offset) else {
            break;
        };
        if top >= screen_height {
            break;
        }
        let bottom = top.saturating_add(scale).min(screen_height);

        for (sprite_x, pixel) in row.iter().enumerate() {
            if *pixel == 0 {
                continue;
            }

            let Some(x_offset) = sprite_x.checked_mul(scale) else {
                break;
            };
            let Some(left) = start_x.checked_add(x_offset) else {
                break;
            };
            if left >= screen_width {
                break;
            }
            let right = left.saturating_add(scale).min(screen_width);

            for y in top..bottom {
                for x in left..right {
                    buffer[y * screen_width + x] = MINT_GREEN;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{MINT_GREEN, draw_sprite};

    #[test]
    fn colored_sprite_pixels_are_drawn_and_transparent_pixels_are_preserved() {
        let mut buffer = vec![0x0012_3456; 16 * 16];

        draw_sprite(&mut buffer, 16, 0, 0, 1);

        assert_eq!(buffer[6 * 16 + 2], MINT_GREEN);
        assert_eq!(buffer[6 * 16 + 5], 0x0012_3456);
    }

    #[test]
    fn scale_expands_a_sprite_pixel_to_a_block() {
        let mut buffer = vec![0; 32 * 32];

        draw_sprite(&mut buffer, 32, 5, 6, 2);

        for y in 8..10 {
            for x in 19..21 {
                assert_eq!(buffer[y * 32 + x], MINT_GREEN);
            }
        }
    }

    #[test]
    fn sprite_is_clipped_at_framebuffer_edges() {
        let mut buffer = vec![0; 10 * 10];

        draw_sprite(&mut buffer, 10, 7, 0, 1);

        assert_eq!(buffer[6 * 10 + 9], MINT_GREEN);
    }

    #[test]
    fn zero_width_and_zero_scale_are_safe() {
        let mut buffer = vec![0; 16];

        draw_sprite(&mut buffer, 0, 0, 0, 1);
        draw_sprite(&mut buffer, 4, 0, 0, 0);

        assert_eq!(buffer, vec![0; 16]);
    }
}
