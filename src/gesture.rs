use crate::event::CharmEvent;
use core::time::Duration;

const MAX_TAP_TIME: Duration = Duration::from_millis(300);
const MAX_GAP: Duration = Duration::from_millis(400);
const MAX_TAP_DISTANCE: i32 = 60;
const HOLD_TIME: Duration = Duration::from_millis(500);
const MAX_HOLD_DISTANCE: i32 = 30;

type Position = (i32, i32);

/// Turns touches into events: two quick taps are a double tap, and holding
/// still is the talk button. Call `update` once per frame.
#[derive(Default)]
pub struct GestureDetector {
    pressed: Option<(Duration, Position)>,
    last_tap: Option<(Duration, Position)>,
    moved: bool,
    holding: bool,
}

impl GestureDetector {
    pub fn update(&mut self, now: Duration, position: Option<Position>) -> Option<CharmEvent> {
        match (self.pressed, position) {
            (None, Some(position)) => {
                self.pressed = Some((now, position));
                self.moved = false;
                self.last_tap
                    .take()
                    .is_some_and(|(ended_at, last)| {
                        now.saturating_sub(ended_at) <= MAX_GAP
                            && is_near(position, last, MAX_TAP_DISTANCE)
                    })
                    .then_some(CharmEvent::DoubleTap)
            }
            (Some((started_at, start)), Some(position)) => {
                self.moved |= !is_near(position, start, MAX_HOLD_DISTANCE);
                if self.holding || self.moved || now.saturating_sub(started_at) < HOLD_TIME {
                    return None;
                }
                self.holding = true;
                Some(CharmEvent::ButtonPressed)
            }
            (Some((started_at, start)), None) => {
                self.pressed = None;
                self.last_tap =
                    (now.saturating_sub(started_at) <= MAX_TAP_TIME).then_some((now, start));
                core::mem::take(&mut self.holding).then_some(CharmEvent::ButtonReleased)
            }
            (None, None) => None,
        }
    }
}

fn is_near(a: Position, b: Position, distance: i32) -> bool {
    (a.0 - b.0).abs() <= distance && (a.1 - b.1).abs() <= distance
}

#[cfg(test)]
mod tests {
    use super::GestureDetector;
    use crate::event::CharmEvent::{self, ButtonPressed, ButtonReleased, DoubleTap};
    use std::time::Duration;

    /// Each step is a time in ms and the touched position, if any.
    fn events(steps: &[(u64, Option<(i32, i32)>)]) -> Vec<(u64, CharmEvent)> {
        let mut detector = GestureDetector::default();
        steps
            .iter()
            .filter_map(|(at, position)| {
                let event = detector.update(Duration::from_millis(*at), *position)?;
                Some((*at, event))
            })
            .collect()
    }

    const A: Option<(i32, i32)> = Some((180, 180));
    const NEAR_A: Option<(i32, i32)> = Some((200, 170));
    const FAR: Option<(i32, i32)> = Some((300, 180));

    #[test]
    fn two_quick_taps_are_detected_once_on_the_second_press() {
        let steps = [(0, A), (50, A), (100, None), (250, NEAR_A), (270, NEAR_A)];
        assert_eq!(events(&steps), [(250, DoubleTap)]);
    }

    #[test]
    fn single_slow_and_distant_taps_are_ignored() {
        assert!(events(&[(0, A), (100, None), (2000, None)]).is_empty());
        assert!(events(&[(0, A), (100, None), (501, A)]).is_empty());
        assert!(events(&[(0, A), (100, None), (250, FAR)]).is_empty());
    }

    #[test]
    fn a_long_press_does_not_count_as_the_first_tap() {
        assert!(events(&[(0, A), (301, None), (400, A)]).is_empty());
    }

    #[test]
    fn holding_still_presses_once_and_releases_even_after_moving() {
        let steps = [(0, A), (499, NEAR_A), (500, A), (600, FAR), (900, None)];
        assert_eq!(
            events(&steps),
            [(500, ButtonPressed), (900, ButtonReleased)]
        );
    }

    #[test]
    fn dragging_is_not_a_hold() {
        assert!(events(&[(0, A), (200, FAR), (400, A), (900, A), (950, None)]).is_empty());
    }
}
