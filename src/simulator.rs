use crate::animation::BlinkAnimator;
use crate::character::draw_character_body;
use crate::event::CharmEvent;
use crate::expression::{Motion, draw_expression};
use crate::eyes::{LEFT_EYE, RIGHT_EYE};
use crate::geometry::is_inside_display;
use crate::qr::{EMPTY_QR_STORAGE, draw_qr_code, encode_portfolio_qr};
use crate::state::{CharmState, handle_event, simulated_event};
use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};
use std::mem::discriminant;
use std::time::{Duration, Instant};

const WIDTH: usize = 360;
const HEIGHT: usize = 360;
const BACKGROUND_COLOR: u32 = 0x0018_1818;
const DISPLAY_COLOR: u32 = 0x0000_0000;

pub fn run_simulator() -> Result<(), Box<dyn std::error::Error>> {
    let mut window = Window::new("AI Charm", WIDTH, HEIGHT, WindowOptions::default())?;
    window.set_target_fps(60);
    let mut buffer: Vec<u32> = vec![0; WIDTH * HEIGHT];

    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let index = y * WIDTH + x;
            buffer[index] = if is_inside_display(x as i32, y as i32) {
                DISPLAY_COLOR
            } else {
                BACKGROUND_COLOR
            };
        }
    }

    draw_character_body(&mut buffer, WIDTH, HEIGHT);
    let background = buffer.clone();
    let mut qr_storage = EMPTY_QR_STORAGE;
    let qr_code = encode_portfolio_qr(&mut qr_storage).map_err(|error| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, error.to_string())
    })?;
    let mut qr_background = background.clone();
    draw_qr_code(&mut qr_background, WIDTH, HEIGHT, &qr_code)
        .map_err(|error| std::io::Error::new(std::io::ErrorKind::InvalidInput, error))?;
    let mut eyes = [LEFT_EYE, RIGHT_EYE];
    let mut state = CharmState::Idle;
    let mut debug_enabled = false;
    let mut space_was_down = false;
    let mut mouse_was_down = false;
    let mut last_mouse_pos = None;
    let mut last_state = discriminant(&state);
    let mut state_started_at = Duration::ZERO;
    let start_time = Instant::now();
    let mut blink = BlinkAnimator::new(0x5449_434B);
    update_title(&mut window, &state, debug_enabled);

    while window.is_open() && !window.is_key_down(Key::Escape) {
        let space_is_down = window.is_key_down(Key::Space);
        if space_is_down && !space_was_down {
            transition(
                &mut window,
                &mut state,
                CharmEvent::ButtonPressed,
                debug_enabled,
            );
        } else if !space_is_down && space_was_down {
            transition(
                &mut window,
                &mut state,
                CharmEvent::ButtonReleased,
                debug_enabled,
            );
        }
        space_was_down = space_is_down;

        let mouse_is_down = window.get_mouse_down(MouseButton::Left);
        if mouse_is_down && !mouse_was_down {
            transition(
                &mut window,
                &mut state,
                CharmEvent::ButtonPressed,
                debug_enabled,
            );
        } else if !mouse_is_down && mouse_was_down {
            transition(
                &mut window,
                &mut state,
                CharmEvent::ButtonReleased,
                debug_enabled,
            );
        }
        mouse_was_down = mouse_is_down;

        if window.is_key_pressed(Key::Q, KeyRepeat::No) {
            transition(
                &mut window,
                &mut state,
                CharmEvent::DoubleTap,
                debug_enabled,
            );
        }
        if window.is_key_pressed(Key::R, KeyRepeat::No) {
            transition(
                &mut window,
                &mut state,
                CharmEvent::ResponseReceived,
                debug_enabled,
            );
        }
        if window.is_key_pressed(Key::Enter, KeyRepeat::No) {
            transition(
                &mut window,
                &mut state,
                CharmEvent::AudioFinished,
                debug_enabled,
            );
        }
        if window.is_key_pressed(Key::D, KeyRepeat::No) {
            debug_enabled = !debug_enabled;
            update_title(&mut window, &state, debug_enabled);
        }

        let horizontal = i32::from(window.is_key_pressed(Key::Right, KeyRepeat::No))
            - i32::from(window.is_key_pressed(Key::Left, KeyRepeat::No));
        let vertical = i32::from(window.is_key_pressed(Key::Down, KeyRepeat::No))
            - i32::from(window.is_key_pressed(Key::Up, KeyRepeat::No));
        if horizontal != 0 || vertical != 0 {
            for eye in &mut eyes {
                eye.look_at(
                    eye.pupil_offset_x + horizontal * 3,
                    eye.pupil_offset_y + vertical * 3,
                );
            }
        }
        if window.is_key_pressed(Key::C, KeyRepeat::No) {
            for eye in &mut eyes {
                eye.reset_gaze();
            }
        }

        if let Some(mouse_pos @ (mouse_x, mouse_y)) = window.get_mouse_pos(MouseMode::Pass)
            && last_mouse_pos != Some(mouse_pos)
        {
            for eye in &mut eyes {
                eye.look_at(
                    (mouse_x.round() as i32 - eye.x) / 4,
                    (mouse_y.round() as i32 - eye.y) / 4,
                );
            }
            last_mouse_pos = Some(mouse_pos);
        }

        let now = start_time.elapsed();
        if discriminant(&state) != last_state {
            last_state = discriminant(&state);
            state_started_at = now;
        }
        let elapsed = now.saturating_sub(state_started_at);
        let event = match &state {
            CharmState::ShowingQR if elapsed >= Duration::from_secs(5) => Some(CharmEvent::Timeout),
            state => simulated_event(state, elapsed),
        };
        if let Some(event) = event {
            transition(&mut window, &mut state, event, debug_enabled);
        }
        let is_showing_qr = matches!(&state, CharmState::ShowingQR);
        buffer.copy_from_slice(if is_showing_qr {
            &qr_background
        } else {
            &background
        });
        if !is_showing_qr {
            let motion = Motion {
                now,
                openness: blink.update(now),
                // There is no microphone here, so Tick hears a made-up voice.
                voice: (now.as_secs_f32() * 4.0).sin().max(0.0),
            };
            draw_expression(&mut buffer, WIDTH, HEIGHT, &state, &eyes, motion);
        }
        window.update_with_buffer(&buffer, WIDTH, HEIGHT)?;
    }

    Ok(())
}

fn transition(window: &mut Window, state: &mut CharmState, event: CharmEvent, debug_enabled: bool) {
    let accepted = handle_event(state, event);
    let state_name = state_name(state);
    let status = if accepted {
        String::new()
    } else {
        format!(" [Unhandled: {event:?}]")
    };
    let debug_suffix = if debug_enabled { " [Debug]" } else { "" };
    window.set_title(&format!("AI Charm [{state_name}]{debug_suffix}{status}"));
}

fn update_title(window: &mut Window, state: &CharmState, debug_enabled: bool) {
    let debug_suffix = if debug_enabled { " [Debug]" } else { "" };
    window.set_title(&format!("AI Charm [{}]{debug_suffix}", state_name(state)));
}

fn state_name(state: &CharmState) -> &'static str {
    match state {
        CharmState::Idle => "Idle",
        CharmState::Listening => "Listening",
        CharmState::Thinking => "Thinking",
        CharmState::ShowingQR => "Showing QR",
        CharmState::Error => "Error",
        CharmState::Speaking => "Speaking",
    }
}
