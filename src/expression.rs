use crate::character::{OUTLINE_COLOR, draw_idle_brows, draw_line, draw_smile};
use crate::eyes::{Eye, draw_ellipse, draw_eye};
use crate::state::CharmState;
use core::time::Duration;

/// Left, top, right, and bottom (exclusive) of everything `draw_expression`
/// can draw.
#[allow(dead_code)] // the firmware redraws only this area
pub const BOUNDS: (usize, usize, usize, usize) = (117, 103, 244, 226);

const MOUTH_COLOR: u32 = 0x00A8_3E32;
const MOUTH_CENTER: (i32, i32) = (180, 211);
const WIDE_EYE_HEIGHT: i32 = 74;

const SPEAKING_STEP_MS: u128 = 100;
const SPEAKING_MOUTH: [(i32, i32); 8] = [
    (17, 5),
    (15, 11),
    (18, 7),
    (13, 14),
    (16, 9),
    (18, 4),
    (14, 12),
    (17, 8),
];

const THINKING_STEP_MS: u128 = 1_200;
const THINKING_GAZE: [(i32, i32); 2] = [(9, -14), (-9, -14)];

/// Draws the brows, mouth, and eyes for `state` over a character body.
/// `now` drives the animated expressions and `openness` the blink.
pub fn draw_expression(
    buffer: &mut [u32],
    width: usize,
    height: usize,
    state: &CharmState,
    eyes: &[Eye; 2],
    now: Duration,
    openness: f32,
) {
    let mut line = |start, end| draw_line(buffer, width, height, start, end, 3, OUTLINE_COLOR);
    match state {
        CharmState::Listening => {
            line((118, 111), (164, 105));
            line((196, 105), (242, 111));
            draw_open_mouth(buffer, width, height, (9, 9));
        }
        CharmState::Thinking => {
            line((118, 108), (164, 104));
            line((196, 124), (242, 118));
            line((170, 214), (192, 209));
        }
        CharmState::Speaking => {
            draw_idle_brows(buffer, width, height);
            let radii = SPEAKING_MOUTH[step(now, SPEAKING_STEP_MS, SPEAKING_MOUTH.len())];
            draw_open_mouth(buffer, width, height, radii);
        }
        CharmState::Idle | CharmState::ShowingQR | CharmState::Error => {
            draw_idle_brows(buffer, width, height);
            draw_smile(buffer, width, height);
        }
    }

    for eye in eyes {
        let mut eye = Eye { ..*eye };
        match state {
            CharmState::Listening => eye.height = WIDE_EYE_HEIGHT,
            CharmState::Thinking => {
                let (x, y) = THINKING_GAZE[step(now, THINKING_STEP_MS, THINKING_GAZE.len())];
                eye.look_at(x, y);
            }
            _ => {}
        }
        draw_eye(buffer, width, height, &eye, openness);
    }
}

fn step(now: Duration, step_ms: u128, count: usize) -> usize {
    (now.as_millis() / step_ms % count as u128) as usize
}

fn draw_open_mouth(buffer: &mut [u32], width: usize, height: usize, radii: (i32, i32)) {
    let inner = (radii.0 - 3, radii.1 - 3);
    draw_ellipse(buffer, width, height, MOUTH_CENTER, radii, OUTLINE_COLOR);
    draw_ellipse(buffer, width, height, MOUTH_CENTER, inner, MOUTH_COLOR);
}

#[cfg(test)]
mod tests {
    use super::{BOUNDS, SPEAKING_MOUTH, draw_expression};
    use crate::character::{draw_character_base, draw_character_body};
    use crate::eyes::{LEFT_EYE, RIGHT_EYE, draw_eye};
    use crate::state::CharmState;
    use std::time::Duration;

    const SIZE: usize = 360;

    fn face(state: CharmState, now_ms: u64) -> Vec<u32> {
        let mut buffer = vec![0; SIZE * SIZE];
        draw_character_body(&mut buffer, SIZE, SIZE);
        let now = Duration::from_millis(now_ms);
        let eyes = [LEFT_EYE, RIGHT_EYE];
        draw_expression(&mut buffer, SIZE, SIZE, &state, &eyes, now, 1.0);
        buffer
    }

    #[test]
    fn idle_expression_matches_the_character_base_with_eyes() {
        let mut expected = vec![0; SIZE * SIZE];
        draw_character_base(&mut expected, SIZE, SIZE);
        for eye in [LEFT_EYE, RIGHT_EYE] {
            draw_eye(&mut expected, SIZE, SIZE, &eye, 1.0);
        }

        assert!(face(CharmState::Idle, 0) == expected);
    }

    #[test]
    fn every_conversation_state_has_its_own_face() {
        let faces = [
            CharmState::Idle,
            CharmState::Listening,
            CharmState::Thinking,
            CharmState::Speaking,
        ]
        .map(|state| face(state, 0));

        for (index, first) in faces.iter().enumerate() {
            for second in &faces[index + 1..] {
                assert!(first != second);
            }
        }
    }

    #[test]
    fn expressions_stay_inside_their_bounds() {
        let (left, top, right, bottom) = BOUNDS;
        let mut body = vec![0; SIZE * SIZE];
        draw_character_body(&mut body, SIZE, SIZE);

        let mut faces = vec![
            face(CharmState::Idle, 0),
            face(CharmState::Listening, 0),
            face(CharmState::Thinking, 0),
            face(CharmState::Thinking, 1_200),
        ];
        for step in 0..SPEAKING_MOUTH.len() as u64 {
            faces.push(face(CharmState::Speaking, step * 100));
        }
        for face in faces {
            for (index, (pixel, body_pixel)) in face.iter().zip(&body).enumerate() {
                let (x, y) = (index % SIZE, index / SIZE);
                let inside = (left..right).contains(&x) && (top..bottom).contains(&y);
                assert!(inside || pixel == body_pixel, "drew outside at {x},{y}");
            }
        }
    }

    #[test]
    fn only_thinking_and_speaking_change_over_time() {
        let changes = |state: fn() -> CharmState, ms| face(state(), 0) != face(state(), ms);

        assert!(changes(|| CharmState::Speaking, 100));
        assert!(changes(|| CharmState::Thinking, 1_200));
        assert!(!changes(|| CharmState::Listening, 1_200));
        assert!(!changes(|| CharmState::Idle, 1_200));
    }
}
