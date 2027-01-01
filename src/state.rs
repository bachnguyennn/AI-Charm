use crate::event::CharmEvent;
use crate::face::Expression;
use core::time::Duration;

/// Tick is glad for a moment after a conversation, and when it wakes up.
const GLAD_TIME: Duration = Duration::from_millis(1_500);
const SLEEPY_AFTER: Duration = Duration::from_secs(60);
const SLEEPING_AFTER: Duration = Duration::from_secs(75);

#[derive(Debug, PartialEq)]
pub enum CharmState {
    Idle,
    Listening,
    Thinking,
    ShowingQR,
    /// A phone can give Tick a Wi-Fi network.
    SettingUp,
    Offline,
    Error,
    Speaking,
}

pub fn handle_event(state: &mut CharmState, event: CharmEvent) -> bool {
    let next_state = match (&*state, &event) {
        (CharmState::Idle, CharmEvent::ButtonPressed) => Some(CharmState::Listening),
        // The timeout comes when the memory for the recording is full.
        (CharmState::Listening, CharmEvent::ButtonReleased | CharmEvent::Timeout) => {
            Some(CharmState::Thinking)
        }
        (CharmState::Thinking, CharmEvent::ResponseReceived) => Some(CharmState::Speaking),
        // There can be nothing to say, and a tap stops Tick.
        (
            CharmState::Thinking | CharmState::Speaking,
            CharmEvent::AudioFinished | CharmEvent::Tap,
        ) => Some(CharmState::Idle),
        (CharmState::Thinking | CharmState::Speaking, CharmEvent::QrRequested) => {
            Some(CharmState::ShowingQR)
        }
        (CharmState::Thinking, CharmEvent::Offline) => Some(CharmState::Offline),
        (
            CharmState::Listening | CharmState::Thinking | CharmState::Speaking,
            CharmEvent::AudioFailed,
        )
        | (CharmState::SettingUp, CharmEvent::SetupFailed) => Some(CharmState::Error),
        (CharmState::Idle, CharmEvent::DoubleTap) => Some(CharmState::ShowingQR),
        // Setup needs two deliberate touches: a double tap, then holding the QR code.
        (CharmState::ShowingQR, CharmEvent::ButtonPressed) => Some(CharmState::SettingUp),
        (CharmState::ShowingQR | CharmState::SettingUp, CharmEvent::Tap)
        | (
            CharmState::ShowingQR | CharmState::SettingUp | CharmState::Offline | CharmState::Error,
            CharmEvent::Timeout,
        ) => Some(CharmState::Idle),
        _ => None,
    };

    if let Some(next_state) = next_state {
        *state = next_state;
        true
    } else {
        false
    }
}

/// The face for `state`, which began `elapsed` ago. `untouched` is the time
/// since the last touch.
pub fn expression(state: &CharmState, elapsed: Duration, untouched: Duration) -> Expression {
    match state {
        CharmState::Listening => Expression::Listening,
        CharmState::Thinking => Expression::Thinking,
        CharmState::Speaking => Expression::Speaking,
        CharmState::Error => Expression::Error,
        CharmState::Offline => Expression::Disconnected,
        CharmState::ShowingQR | CharmState::SettingUp => Expression::Idle,
        CharmState::Idle => match elapsed.min(untouched) {
            _ if elapsed < GLAD_TIME => Expression::Happy,
            quiet if quiet >= SLEEPING_AFTER => Expression::Sleeping,
            quiet if quiet >= SLEEPY_AFTER => Expression::Sleepy,
            _ => Expression::Idle,
        },
    }
}

/// Stands in for the backend and speaker, so a conversation finishes by itself.
/// shortcut: fixed times, replace when real responses and audio exist
pub fn simulated_event(state: &CharmState, elapsed: Duration) -> Option<CharmEvent> {
    match state {
        CharmState::Thinking if elapsed >= Duration::from_secs(3) => {
            Some(CharmEvent::ResponseReceived)
        }
        CharmState::Speaking if elapsed >= Duration::from_secs(4) => {
            Some(CharmEvent::AudioFinished)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tap_closes_a_code() {
        for mut state in [CharmState::ShowingQR, CharmState::SettingUp] {
            assert!(handle_event(&mut state, CharmEvent::Tap));
            assert_eq!(state, CharmState::Idle);
        }
    }

    #[test]
    fn a_failed_setup_shows_the_worried_face() {
        let mut state = CharmState::SettingUp;
        assert!(handle_event(&mut state, CharmEvent::SetupFailed));
        assert_eq!(state, CharmState::Error);
    }

    #[test]
    fn a_lost_finger_while_listening_never_asks_anything() {
        // The firmware sends `AudioFailed` when the touch sensor stops answering, and
        // the detector then reports a release.
        let mut state = CharmState::Listening;
        assert!(handle_event(&mut state, CharmEvent::AudioFailed));
        assert!(!handle_event(&mut state, CharmEvent::ButtonReleased));
        assert_eq!(state, CharmState::Error);
    }

    #[test]
    fn an_idle_tick_is_glad_then_calm_then_sleeps_until_a_touch() {
        let seconds = Duration::from_secs;
        let idle = |elapsed, untouched| {
            expression(&CharmState::Idle, seconds(elapsed), seconds(untouched))
        };

        assert_eq!(idle(0, 0), Expression::Happy);
        assert_eq!(idle(2, 90), Expression::Idle);
        assert_eq!(idle(59, 59), Expression::Idle);
        assert_eq!(idle(60, 60), Expression::Sleepy);
        assert_eq!(idle(75, 75), Expression::Sleeping);
        assert_eq!(idle(900, 0), Expression::Idle);
        let listening = expression(&CharmState::Listening, seconds(90), seconds(90));
        assert_eq!(listening, Expression::Listening);
    }

    #[test]
    fn a_conversation_finishes_by_itself_after_the_button_is_released() {
        let mut state = CharmState::Thinking;
        let second = Duration::from_secs(1);

        assert_eq!(simulated_event(&state, second), None);
        for expected in [CharmState::Speaking, CharmState::Idle] {
            let event = simulated_event(&state, second * 4).unwrap();
            assert!(handle_event(&mut state, event));
            assert_eq!(state, expected);
        }
        assert_eq!(simulated_event(&state, second * 60), None);
    }

    #[test]
    fn button_pressed_from_idle_enters_listening() {
        let mut state = CharmState::Idle;

        assert!(handle_event(&mut state, CharmEvent::ButtonPressed));

        assert_eq!(state, CharmState::Listening);
    }

    #[test]
    fn button_released_from_listening_enters_thinking() {
        let mut state = CharmState::Listening;

        assert!(handle_event(&mut state, CharmEvent::ButtonReleased));

        assert_eq!(state, CharmState::Thinking);
    }

    #[test]
    fn response_received_from_thinking_enters_speaking() {
        let mut state = CharmState::Thinking;

        assert!(handle_event(&mut state, CharmEvent::ResponseReceived));

        assert_eq!(state, CharmState::Speaking);
    }

    #[test]
    fn audio_finished_from_speaking_enters_idle() {
        let mut state = CharmState::Speaking;

        assert!(handle_event(&mut state, CharmEvent::AudioFinished));

        assert_eq!(state, CharmState::Idle);
    }

    #[test]
    fn a_full_recording_is_answered_and_the_late_release_is_ignored() {
        let mut state = CharmState::Listening;
        assert!(handle_event(&mut state, CharmEvent::Timeout));
        assert_eq!(state, CharmState::Thinking);
        assert!(!handle_event(&mut state, CharmEvent::ButtonReleased));
        assert!(handle_event(&mut state, CharmEvent::ResponseReceived));
        assert!(!handle_event(&mut state, CharmEvent::ButtonReleased));
    }

    #[test]
    fn a_silent_recording_goes_back_to_idle() {
        let mut state = CharmState::Thinking;
        assert!(handle_event(&mut state, CharmEvent::AudioFinished));
        assert_eq!(state, CharmState::Idle);
    }

    #[test]
    fn a_tap_cancels_an_answer_and_leaves_setup() {
        for (mut state, expected) in [
            (CharmState::Speaking, Some(CharmState::Idle)),
            (CharmState::Idle, None),
            (CharmState::Listening, None),
            (CharmState::Thinking, Some(CharmState::Idle)),
            (CharmState::ShowingQR, Some(CharmState::Idle)),
            (CharmState::SettingUp, Some(CharmState::Idle)),
        ] {
            assert_eq!(
                handle_event(&mut state, CharmEvent::Tap).then_some(state),
                expected
            );
        }
    }

    #[test]
    fn broken_audio_shows_an_error_for_a_while() {
        for mut state in [
            CharmState::Listening,
            CharmState::Thinking,
            CharmState::Speaking,
        ] {
            assert!(handle_event(&mut state, CharmEvent::AudioFailed));
            assert_eq!(state, CharmState::Error);
            assert!(handle_event(&mut state, CharmEvent::Timeout));
            assert_eq!(state, CharmState::Idle);
        }
        assert!(!handle_event(
            &mut CharmState::Idle,
            CharmEvent::AudioFailed
        ));
    }

    #[test]
    fn without_a_connection_tick_says_so_and_recovers() {
        let mut state = CharmState::Thinking;
        assert!(handle_event(&mut state, CharmEvent::Offline));
        assert_eq!(state, CharmState::Offline);
        let second = Duration::from_secs(1);
        assert_eq!(expression(&state, second, second), Expression::Disconnected);
        assert!(handle_event(&mut state, CharmEvent::Timeout));
        assert_eq!(state, CharmState::Idle);
        assert!(!handle_event(&mut state, CharmEvent::Offline));
    }

    #[test]
    fn only_an_answer_can_ask_for_the_qr_code() {
        for mut state in [CharmState::Thinking, CharmState::Speaking] {
            assert!(handle_event(&mut state, CharmEvent::QrRequested));
            assert_eq!(state, CharmState::ShowingQR);
        }
        for mut state in [CharmState::Idle, CharmState::Listening, CharmState::Error] {
            assert!(!handle_event(&mut state, CharmEvent::QrRequested));
        }
    }

    #[test]
    fn setup_opens_only_from_the_qr_code_and_never_listens() {
        let mut state = CharmState::ShowingQR;
        assert!(handle_event(&mut state, CharmEvent::ButtonPressed));
        assert_eq!(state, CharmState::SettingUp);
        assert!(!handle_event(&mut state, CharmEvent::ButtonReleased));
        assert!(!handle_event(&mut state, CharmEvent::ButtonPressed));
        assert!(!handle_event(&mut state, CharmEvent::DoubleTap));
        assert!(handle_event(&mut state, CharmEvent::Timeout));
        assert_eq!(state, CharmState::Idle);
    }

    #[test]
    fn double_tap_from_idle_shows_qr() {
        let mut state = CharmState::Idle;

        assert!(handle_event(&mut state, CharmEvent::DoubleTap));

        assert_eq!(state, CharmState::ShowingQR);
    }

    #[test]
    fn timeout_from_showing_qr_enters_idle() {
        let mut state = CharmState::ShowingQR;

        assert!(handle_event(&mut state, CharmEvent::Timeout));

        assert_eq!(state, CharmState::Idle);
    }

    #[test]
    fn button_pressed_from_thinking_leaves_state_unchanged() {
        let mut state = CharmState::Thinking;

        assert!(!handle_event(&mut state, CharmEvent::ButtonPressed));

        assert_eq!(state, CharmState::Thinking);
    }

    #[test]
    fn double_tap_from_listening_leaves_state_unchanged() {
        let mut state = CharmState::Listening;

        assert!(!handle_event(&mut state, CharmEvent::DoubleTap));

        assert_eq!(state, CharmState::Listening);
    }

    #[test]
    fn full_conversation_cycle() {
        let mut state = CharmState::Idle;

        assert!(handle_event(&mut state, CharmEvent::ButtonPressed));
        assert!(handle_event(&mut state, CharmEvent::ButtonReleased));
        assert!(handle_event(&mut state, CharmEvent::ResponseReceived));
        assert!(handle_event(&mut state, CharmEvent::AudioFinished));

        assert_eq!(state, CharmState::Idle);
    }
}
