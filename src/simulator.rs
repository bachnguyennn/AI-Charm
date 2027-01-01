use crate::clock::Pages;
use crate::event::CharmEvent;
use crate::face::Expression;
use crate::geometry::is_inside_display;
use crate::motion::{Animator, Input};
use crate::painter::Painter;
use crate::qr::{EMPTY_QR_STORAGE, draw_qr_code, encode_portfolio_qr};
use crate::raster::Canvas;
use crate::state::{CharmState, expression, handle_event, simulated_event};
use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Window, WindowOptions};
use std::f32::consts::TAU;
use std::mem::discriminant;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const WIDTH: usize = 360;
const HEIGHT: usize = 360;
const BACKGROUND_COLOR: u32 = 0x0018_1818;

pub fn run_simulator() -> Result<(), Box<dyn std::error::Error>> {
    let mut window = Window::new("AI Charm", WIDTH, HEIGHT, WindowOptions::default())?;
    window.set_target_fps(60);
    let mut frame = vec![0; WIDTH * HEIGHT];
    let mut shown = vec![BACKGROUND_COLOR; WIDTH * HEIGHT];
    let mut painter = Painter::new(&mut Canvas::new(&mut frame, WIDTH, HEIGHT));
    let mut animator = Animator::new(0x5449_434B);
    let mut qr_storage = EMPTY_QR_STORAGE;
    let qr_code = encode_portfolio_qr(&mut qr_storage).map_err(|error| {
        std::io::Error::new(std::io::ErrorKind::InvalidInput, error.to_string())
    })?;
    let mut state = CharmState::Idle;
    let mut pages = Pages::new();
    let mut is_celebrating = false;
    let mut showed_qr = false;
    let mut debug_enabled = false;
    let mut space_was_down = false;
    let mut mouse_was_down = false;
    let mut touched_at = Duration::ZERO;
    // Where the mouse or the arrow keys point. Without it Tick looks around.
    let mut gaze = None;
    let mut last_mouse_pos = window.get_mouse_pos(MouseMode::Pass);
    let mut last_state = discriminant(&state);
    let mut state_started_at = Duration::ZERO;
    let start_time = Instant::now();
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

        let now = start_time.elapsed();
        // What a finger does on the board.
        for (key, event) in [
            (Key::Tab, CharmEvent::SwipeLeft),
            (Key::T, CharmEvent::Tap),
            (Key::Backspace, CharmEvent::DoubleTap),
        ] {
            if state == CharmState::Idle && window.is_key_pressed(key, KeyRepeat::No) {
                pages.handle(event, now);
                touched_at = now;
            }
        }
        if state == CharmState::Idle && pages.is_over(now) {
            println!("The study time is over.");
            (state, is_celebrating) = (CharmState::Speaking, true);
            (touched_at, state_started_at) = (now, now);
        }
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
            let (x, y) = gaze.unwrap_or_default();
            let step = |from: f32, by: i32| (from + by as f32 * 0.25).clamp(-1.0, 1.0);
            gaze = Some((step(x, horizontal), step(y, vertical)));
        }
        if window.is_key_pressed(Key::C, KeyRepeat::No) {
            gaze = None;
        }
        let mouse_pos = window.get_mouse_pos(MouseMode::Pass);
        if mouse_pos != last_mouse_pos {
            gaze = mouse_pos.map(direction);
            last_mouse_pos = mouse_pos;
        }

        let now = start_time.elapsed();
        if mouse_is_down || space_is_down {
            touched_at = now;
        }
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
        let is_showing_qr = state == CharmState::ShowingQR;
        if is_showing_qr {
            if !showed_qr {
                animator.restart();
                painter.erase(&mut Canvas::new(&mut frame, WIDTH, HEIGHT));
                painter.covered(draw_qr_code(&mut frame, WIDTH, HEIGHT, &qr_code)?);
            }
        } else {
            let (voice, round) = made_up_voice(now);
            let mut input = Input {
                voice,
                round,
                microphone: state == CharmState::Listening,
                look: gaze,
            };
            let elapsed = now.saturating_sub(state_started_at);
            let mut expression = expression(&state, elapsed, now.saturating_sub(touched_at));
            is_celebrating &= state == CharmState::Speaking;
            if is_celebrating {
                expression = Expression::Excited;
            }
            if state != CharmState::Idle {
                pages.show_face();
            }
            if pages.is_studying() {
                (expression, input.look) = (Expression::Idle, Some((0.0, 1.0)));
            }
            let unix = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs() as i64;
            let face = animator.update(now, expression, input);
            let canvas = &mut Canvas::new(&mut frame, WIDTH, HEIGHT);
            match pages.screen(now, Some(unix)) {
                Some(screen) => painter.draw_page(canvas, &face, &screen),
                None => painter.draw(canvas, &face),
            };
        }
        showed_qr = is_showing_qr;
        show(&frame, &mut shown);
        window.update_with_buffer(&shown, WIDTH, HEIGHT)?;
    }

    Ok(())
}

/// Copies the frame and hides the corners that the round screen does not have.
pub fn show(frame: &[u32], shown: &mut [u32]) {
    for (index, (pixel, shown)) in frame.iter().zip(shown).enumerate() {
        if is_inside_display((index % WIDTH) as i32, (index / WIDTH) as i32) {
            *shown = *pixel;
        }
    }
}

/// From the center of the screen to `position`, from -1.0 to 1.0 each.
pub fn direction((x, y): (f32, f32)) -> (f32, f32) {
    (x / 180.0 - 1.0, y / 180.0 - 1.0)
}

/// Loudness and roundness of words with pauses. Only for the desktop, which has no
/// microphone and no speaker: the board uses real sound.
pub fn made_up_voice(now: Duration) -> (f32, f32) {
    let wave = |period: f32| (now.as_secs_f32() * TAU / period).sin();
    let syllables = 0.5 + 0.3 * wave(0.36) + 0.2 * wave(0.55);
    let phrase = (1.4 + 2.0 * wave(2.3)).clamp(0.0, 1.0);
    (syllables * phrase, 0.5 + 0.5 * wave(1.3))
}

fn transition(window: &mut Window, state: &mut CharmState, event: CharmEvent, debug_enabled: bool) {
    // Setup exists only on the board, and nothing here could end it.
    if *state == CharmState::ShowingQR && event == CharmEvent::ButtonPressed {
        return;
    }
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
        CharmState::SettingUp => "Setting up",
        CharmState::Offline => "Offline",
        CharmState::Error => "Error",
        CharmState::Speaking => "Speaking",
    }
}
