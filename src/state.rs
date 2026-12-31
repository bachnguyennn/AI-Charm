use crate::event::CharmEvent;
use core::time::Duration;

#[derive(Debug, PartialEq)]
pub enum CharmState {
    Idle,
    Listening,
    Thinking,
    ShowingQR,
    Error,
    Speaking,
}

pub fn handle_event(state: &mut CharmState, event: CharmEvent) -> bool {
    let next_state = match (&*state, &event) {
        (CharmState::Idle, CharmEvent::ButtonPressed) => Some(CharmState::Listening),
        (CharmState::Listening, CharmEvent::ButtonReleased) => Some(CharmState::Thinking),
        (CharmState::Thinking, CharmEvent::ResponseReceived) => Some(CharmState::Speaking),
        (CharmState::Speaking, CharmEvent::AudioFinished) => Some(CharmState::Idle),
        (CharmState::Idle, CharmEvent::DoubleTap) => Some(CharmState::ShowingQR),
        (CharmState::ShowingQR, CharmEvent::Timeout) => Some(CharmState::Idle),
        _ => None,
    };

    if let Some(next_state) = next_state {
        *state = next_state;
        true
    } else {
        false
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
