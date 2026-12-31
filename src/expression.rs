use crate::character::{OUTLINE_COLOR, draw_idle_brows, draw_line, draw_smile};
use crate::eyes::{Eye, draw_ellipse, draw_eye};
use crate::state::CharmState;
use core::time::Duration;

/// Left, top, right, and bottom (exclusive) of everything `draw_expression`
/// can draw.
#[allow(dead_code)] // the firmware redraws only this area
pub const BOUNDS: (usize, usize, usize, usize) = (82, 98, 279, 226);

const MOUTH_COLOR: u32 = 0x00A8_3E32;
const MOUTH_CENTER: (i32, i32) = (180, 211);

const LISTENING_EYE_HEIGHT: f32 = 68.0;
const VOICE_EYE_GROWTH: f32 = 10.0;
const VOICE_BOUNCE: f32 = 5.0;
const BOUNCE_PERIOD_MS: u128 = 800;

const WAVE_CENTER: (i32, i32) = (180, 202);
const WAVE_PERIOD_MS: u128 = 900;
/// Distance from the center and half the height at full volume.
const WAVES: [(i32, f32); 3] = [(74, 8.0), (85, 13.0), (96, 18.0)];
const QUIET_WAVE: f32 = 1.0;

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

/// What moves the face in one frame.
#[derive(Clone, Copy)]
pub struct Motion {
    /// Drives the animated expressions.
    pub now: Duration,
    /// Blink, from 0.0 closed to 1.0 open.
    pub openness: f32,
    /// Loudness of the voice Tick hears, from 0.0 to 1.0.
    pub voice: f32,
}

/// Draws the brows, mouth, and eyes for `state` over a character body.
pub fn draw_expression(
    buffer: &mut [u32],
    width: usize,
    height: usize,
    state: &CharmState,
    eyes: &[Eye; 2],
    motion: Motion,
) {
    let Motion {
        now,
        openness,
        voice,
    } = motion;
    let bounce = match state {
        CharmState::Listening => {
            let hop = sine(turns(now, BOUNCE_PERIOD_MS)).abs();
            libm::roundf(VOICE_BOUNCE * voice * hop) as i32
        }
        _ => 0,
    };
    let mut line = |start, end| draw_line(buffer, width, height, start, end, 3, OUTLINE_COLOR);
    match state {
        CharmState::Listening => {
            line((118, 111 - bounce), (164, 105 - bounce));
            line((196, 105 - bounce), (242, 111 - bounce));
            draw_open_mouth(buffer, width, height, (9, 9), bounce);
            draw_sound_waves(buffer, width, height, now, voice);
        }
        CharmState::Thinking => {
            line((118, 108), (164, 104));
            line((196, 124), (242, 118));
            line((170, 214), (192, 209));
        }
        CharmState::Speaking => {
            draw_idle_brows(buffer, width, height);
            let radii = SPEAKING_MOUTH[step(now, SPEAKING_STEP_MS, SPEAKING_MOUTH.len())];
            draw_open_mouth(buffer, width, height, radii, 0);
        }
        CharmState::Idle | CharmState::ShowingQR | CharmState::Error => {
            draw_idle_brows(buffer, width, height);
            draw_smile(buffer, width, height);
        }
    }

    for eye in eyes {
        let mut eye = Eye { ..*eye };
        match state {
            CharmState::Listening => {
                eye.height = libm::roundf(LISTENING_EYE_HEIGHT + VOICE_EYE_GROWTH * voice) as i32;
                eye.y -= bounce;
            }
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

fn draw_open_mouth(
    buffer: &mut [u32],
    width: usize,
    height: usize,
    radii: (i32, i32),
    bounce: i32,
) {
    let center = (MOUTH_CENTER.0, MOUTH_CENTER.1 - bounce);
    let inner = (radii.0 - 3, radii.1 - 3);
    draw_ellipse(buffer, width, height, center, radii, OUTLINE_COLOR);
    draw_ellipse(buffer, width, height, center, inner, MOUTH_COLOR);
}

/// Curved lines beside the cheeks. They are only dots in silence.
fn draw_sound_waves(buffer: &mut [u32], width: usize, height: usize, now: Duration, voice: f32) {
    let (center_x, center_y) = WAVE_CENTER;
    for (index, (distance, tallest)) in WAVES.into_iter().enumerate() {
        // Each line follows the outer one, so the sound travels toward Tick.
        let ripple = 0.7 + 0.3 * sine(turns(now, WAVE_PERIOD_MS) + index as f32 * 0.25);
        let half_height = libm::roundf(QUIET_WAVE + (tallest - QUIET_WAVE) * voice * ripple) as i32;
        for side in [-1, 1] {
            let point = |dy: i32| {
                let x = center_x + side * (distance - dy * dy / 40);
                (x, center_y + dy)
            };
            for dy in -half_height..half_height {
                let (start, end) = (point(dy), point(dy + 1));
                draw_line(buffer, width, height, start, end, 3, OUTLINE_COLOR);
            }
        }
    }
}

/// How far `now` is into a repeating period, from 0.0 to 1.0.
fn turns(now: Duration, period_ms: u128) -> f32 {
    (now.as_millis() % period_ms) as f32 / period_ms as f32
}

/// Close to a sine wave with a period of 1.0. `libm::sinf` uses `f64`, which
/// the ESP32-S3 has no hardware for.
fn sine(turns: f32) -> f32 {
    let x = turns - libm::floorf(turns);
    if x < 0.5 {
        16.0 * x * (0.5 - x)
    } else {
        -16.0 * (x - 0.5) * (1.0 - x)
    }
}

#[cfg(test)]
mod tests {
    use super::{BOUNDS, Motion, SPEAKING_MOUTH, draw_expression};
    use crate::character::{draw_character_base, draw_character_body};
    use crate::eyes::{LEFT_EYE, RIGHT_EYE, draw_eye};
    use crate::state::CharmState;
    use std::time::Duration;

    const SIZE: usize = 360;

    fn face(state: CharmState, now_ms: u64) -> Vec<u32> {
        face_hearing(state, now_ms, 0.0)
    }

    fn face_hearing(state: CharmState, now_ms: u64, voice: f32) -> Vec<u32> {
        let mut buffer = vec![0; SIZE * SIZE];
        draw_character_body(&mut buffer, SIZE, SIZE);
        let motion = Motion {
            now: Duration::from_millis(now_ms),
            openness: 1.0,
            voice,
        };
        let eyes = [LEFT_EYE, RIGHT_EYE];
        draw_expression(&mut buffer, SIZE, SIZE, &state, &eyes, motion);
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
            face(CharmState::Thinking, 0),
            face(CharmState::Thinking, 1_200),
        ];
        for now in (0..2_600).step_by(50) {
            for voice in [0.0, 0.5, 1.0] {
                faces.push(face_hearing(CharmState::Listening, now, voice));
            }
        }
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
    fn a_voice_moves_the_listening_face_and_silence_does_not() {
        let moved = |voice| {
            let frames: Vec<_> = (0..40)
                .map(|frame| face_hearing(CharmState::Listening, frame * 50, voice))
                .collect();
            let changed =
                |pair: &[Vec<u32>]| pair[0].iter().zip(&pair[1]).filter(|(a, b)| a != b).count();
            frames.windows(2).map(changed).sum::<usize>()
        };

        assert_eq!(moved(0.0), 0);
        assert!(moved(0.5) > 0);
        assert!(moved(1.0) > moved(0.5));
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
