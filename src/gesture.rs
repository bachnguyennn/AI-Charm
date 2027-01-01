use crate::event::CharmEvent;
use core::time::Duration;

const MAX_TAP_TIME: Duration = Duration::from_millis(300);
const MAX_GAP: Duration = Duration::from_millis(400);
const MAX_TAP_DISTANCE: i32 = 60;
const HOLD_TIME: Duration = Duration::from_millis(500);
const MAX_HOLD_DISTANCE: i32 = 30;

type Position = (i32, i32);

/// Turns touches into events: a short touch is a tap, two quick taps are also a
/// double tap, and holding still is the talk button. Call `update` once per frame.
#[derive(Default)]
pub struct GestureDetector {
    pressed: Option<(Duration, Position)>,
    last_tap: Option<(Duration, Position)>,
    /// This touch moved or did something already, so it is no tap and no hold.
    spent: bool,
    holding: bool,
}

impl GestureDetector {
    /// Until the finger lifts, this touch is no tap and no hold. It can still be the
    /// first half of a double tap.
    pub fn spend_touch(&mut self) {
        self.spent = true;
    }

    /// How long the finger holds the screen without moving, after `ButtonPressed`.
    pub fn held(&self, now: Duration) -> Duration {
        self.pressed
            .filter(|_| self.holding && !self.spent)
            .map_or(Duration::ZERO, |(started_at, _)| {
                now.saturating_sub(started_at)
            })
    }

    pub fn update(&mut self, now: Duration, position: Option<Position>) -> Option<CharmEvent> {
        match (self.pressed, position) {
            (None, Some(position)) => {
                self.pressed = Some((now, position));
                self.spent = self.last_tap.take().is_some_and(|(ended_at, last)| {
                    now.saturating_sub(ended_at) <= MAX_GAP
                        && is_near(position, last, MAX_TAP_DISTANCE)
                });
                self.spent.then_some(CharmEvent::DoubleTap)
            }
            (Some((started_at, start)), Some(position)) => {
                self.spent |= !is_near(position, start, MAX_HOLD_DISTANCE);
                if self.holding || self.spent || now.saturating_sub(started_at) < HOLD_TIME {
                    return None;
                }
                self.holding = true;
                Some(CharmEvent::ButtonPressed)
            }
            (Some((started_at, start)), None) => {
                self.pressed = None;
                let is_short = now.saturating_sub(started_at) <= MAX_TAP_TIME;
                self.last_tap = is_short.then_some((now, start));
                if core::mem::take(&mut self.holding) {
                    Some(CharmEvent::ButtonReleased)
                } else {
                    (is_short && !self.spent).then_some(CharmEvent::Tap)
                }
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
    use crate::event::CharmEvent::{self, ButtonPressed, ButtonReleased, DoubleTap, Tap};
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
        assert_eq!(events(&steps), [(100, Tap), (250, DoubleTap)]);
    }

    #[test]
    fn single_slow_and_distant_taps_are_not_a_double_tap() {
        for last in [(2000, None), (501, A), (250, FAR)] {
            assert_eq!(events(&[(0, A), (100, None), last]), [(100, Tap)]);
        }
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
    fn holding_the_second_tap_of_a_double_tap_does_nothing_more() {
        let steps = [(0, A), (100, None), (250, A), (900, A), (5_000, None)];
        assert_eq!(events(&steps), [(100, Tap), (250, DoubleTap)]);
    }

    #[test]
    fn a_touch_that_wakes_tick_cannot_record_but_can_start_a_double_tap() {
        let mut detector = GestureDetector::default();
        let mut at = |time, position, wakes: bool| {
            let event = detector.update(Duration::from_millis(time), position);
            if wakes {
                detector.spend_touch();
            }
            event
        };
        assert_eq!(at(0, A, true), None);
        assert_eq!(at(900, A, false), None);
        assert_eq!(at(1_000, None, false), None);
        // The next touch works as always.
        assert_eq!(at(2_000, A, false), None);
        assert_eq!(at(2_500, A, false), Some(ButtonPressed));
        assert_eq!(at(3_000, None, false), Some(ButtonReleased));

        assert_eq!(at(4_000, A, true), None);
        assert_eq!(at(4_100, None, false), None);
        assert_eq!(at(4_200, A, false), Some(DoubleTap));
    }

    #[test]
    fn a_hold_is_measured_from_the_touch() {
        let mut detector = GestureDetector::default();
        let ms = Duration::from_millis;
        for time in [0, 499] {
            detector.update(ms(time), A);
            assert_eq!(detector.held(ms(time)), ms(0));
        }
        detector.update(ms(500), A);
        assert_eq!(detector.held(ms(5_000)), ms(5_000));
        detector.update(ms(5_100), None);
        assert_eq!(detector.held(ms(5_200)), ms(0));
    }

    #[test]
    fn dragging_is_not_a_hold_or_a_tap() {
        assert!(events(&[(0, A), (100, FAR), (200, None)]).is_empty());
        assert!(events(&[(0, A), (200, FAR), (400, A), (900, A), (950, None)]).is_empty());
    }
}
