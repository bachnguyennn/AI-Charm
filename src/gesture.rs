use crate::event::CharmEvent;
use core::time::Duration;

const MAX_TAP_TIME: Duration = Duration::from_millis(300);
const MAX_GAP: Duration = Duration::from_millis(400);
const MAX_TAP_DISTANCE: i32 = 60;
const HOLD_TIME: Duration = Duration::from_millis(500);
const MAX_HOLD_DISTANCE: i32 = 30;
const SWIPE_DISTANCE: i32 = 80;
const MAX_SWIPE_TIME: Duration = Duration::from_millis(600);

type Position = (i32, i32);

/// Turns touches into events: a short touch is a tap, two quick taps are also a
/// double tap, moving quickly to the side is a swipe, and holding still is the talk
/// button. Call `update` once per frame.
#[derive(Default)]
pub struct GestureDetector {
    /// A double tap counts when its second finger lifts, so that this touch can still
    /// become a swipe or a hold. Otherwise it counts at once.
    pub waits: bool,
    is_second: bool,
    pressed: Option<(Duration, Position)>,
    last_tap: Option<(Duration, Position)>,
    /// This touch moved or did something already, so it is no tap and no hold.
    spent: bool,
    /// It can no longer become a swipe.
    is_no_swipe: bool,
    has_swiped: bool,
    holding: bool,
}

impl GestureDetector {
    /// Until the finger lifts, this touch is no tap, no swipe, and no hold. It can still
    /// be the first half of a double tap.
    pub fn spend_touch(&mut self) {
        self.spent = true;
        self.is_no_swipe = true;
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
                let is_second = self.last_tap.take().is_some_and(|(ended_at, last)| {
                    now.saturating_sub(ended_at) <= MAX_GAP
                        && is_near(position, last, MAX_TAP_DISTANCE)
                });
                self.is_second = is_second && self.waits;
                self.spent = is_second && !self.waits;
                self.is_no_swipe = self.spent;
                self.spent.then_some(CharmEvent::DoubleTap)
            }
            (Some((started_at, start)), Some(position)) => {
                let has_moved = !is_near(position, start, MAX_HOLD_DISTANCE);
                self.spent |= has_moved;
                // Where a second tap waits, a drag is not the first one.
                self.has_swiped |= has_moved && self.waits;
                let (right, down) = (position.0 - start.0, position.1 - start.1);
                self.is_no_swipe |= self.holding || now.saturating_sub(started_at) > MAX_SWIPE_TIME;
                if !self.is_no_swipe && right.abs() >= SWIPE_DISTANCE.max(2 * down.abs()) {
                    (self.is_no_swipe, self.has_swiped) = (true, true);
                    return Some(if right < 0 {
                        CharmEvent::SwipeLeft
                    } else {
                        CharmEvent::SwipeRight
                    });
                }
                if self.holding || self.spent || now.saturating_sub(started_at) < HOLD_TIME {
                    return None;
                }
                self.holding = true;
                Some(CharmEvent::ButtonPressed)
            }
            (Some((started_at, start)), None) => {
                self.pressed = None;
                let is_short = now.saturating_sub(started_at) <= MAX_TAP_TIME;
                // Two quick swipes are no double tap, and three taps are not two of them.
                let has_swiped = core::mem::take(&mut self.has_swiped);
                let is_second = core::mem::take(&mut self.is_second);
                self.last_tap = (is_short && !has_swiped && !is_second).then_some((now, start));
                let tap = if is_second {
                    CharmEvent::DoubleTap
                } else {
                    CharmEvent::Tap
                };
                if core::mem::take(&mut self.holding) {
                    Some(CharmEvent::ButtonReleased)
                } else {
                    (is_short && !self.spent).then_some(tap)
                }
            }
            (None, None) => None,
        }
    }
}

/// Decides when a touch closes a code on the screen: when any finger lifts that came
/// down on it. People also swipe, hold, or tap fast to get rid of a code.
#[derive(Default)]
pub struct CodeCloser {
    was_touched: bool,
    counts: bool,
}

impl CodeCloser {
    /// A third quick tap after the two that opened the code does not close it. On the
    /// board such taps follow after less than 200 ms.
    const CLOSES_AFTER: Duration = Duration::from_millis(300);

    /// `shown` is how long the code is on the screen, or `None` without one. Call once
    /// per frame.
    pub fn update(&mut self, shown: Option<Duration>, is_touched: bool) -> bool {
        let is_new = is_touched && !self.was_touched;
        let is_lifted = !is_touched && self.was_touched;
        self.was_touched = is_touched;
        self.counts |= is_new;
        // Also forgets a hold on the portfolio code that has just opened setup.
        if shown.is_none_or(|shown| shown < Self::CLOSES_AFTER) {
            self.counts = false;
        }
        is_lifted && core::mem::take(&mut self.counts)
    }
}

fn is_near(a: Position, b: Position, distance: i32) -> bool {
    (a.0 - b.0).abs() <= distance && (a.1 - b.1).abs() <= distance
}

#[cfg(test)]
mod tests {
    use super::{CodeCloser, GestureDetector};
    use crate::event::CharmEvent::{
        self, ButtonPressed, ButtonReleased, DoubleTap, SwipeLeft, SwipeRight, Tap,
    };
    use std::time::Duration;

    #[test]
    fn any_later_touch_closes_a_code_when_it_lifts() {
        let mut closer = CodeCloser::default();
        let mut at = |shown: Option<u64>, is_touched| {
            closer.update(shown.map(Duration::from_millis), is_touched)
        };
        // The double tap that opened it, and a third quick tap.
        assert!(!at(None, true) && !at(Some(0), true) && !at(Some(50), false));
        assert!(!at(Some(200), true) && !at(Some(290), false));
        // A later touch, however long it is.
        assert!(!at(Some(300), true) && at(Some(360), false));
        assert!(!at(Some(1_000), true) && !at(Some(3_000), true) && at(Some(3_010), false));
        assert!(!at(None, false) && !at(None, true) && !at(None, false));
        // The hold that opens setup begins on the other code and ends much later.
        assert!(!at(Some(4_000), true) && !at(Some(6_000), true));
        assert!(!at(Some(0), true) && !at(Some(5_000), false));
        // The code goes away under the finger.
        assert!(!at(Some(6_000), true) && !at(None, true) && !at(Some(0), false));
    }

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
    fn a_quick_way_to_the_side_is_one_swipe() {
        let at = |x, y| Some((x, y));
        let steps = [
            (0, A),
            (50, at(140, 190)),
            (90, at(100, 200)),
            (120, at(20, 200)),
            (150, None),
        ];
        assert_eq!(events(&steps), [(90, SwipeLeft)]);
        // Two from the same place are no double tap.
        let twice = [
            (0, A),
            (90, FAR),
            (150, None),
            (300, A),
            (390, FAR),
            (450, None),
        ];
        assert_eq!(events(&twice), [(90, SwipeRight), (390, SwipeRight)]);
        // Too slow, too steep, too short, or after holding still.
        assert!(events(&[(0, A), (601, FAR), (900, None)]).is_empty());
        assert!(events(&[(0, A), (100, at(270, 240)), (400, None)]).is_empty());
        assert!(events(&[(0, A), (100, at(250, 180)), (400, None)]).is_empty());
        let held = [(0, A), (510, A), (550, FAR), (600, None)];
        assert_eq!(events(&held), [(510, ButtonPressed), (600, ButtonReleased)]);
        // The touch that wakes Tick does nothing else.
        let mut detector = GestureDetector::default();
        detector.update(Duration::ZERO, A);
        detector.spend_touch();
        assert_eq!(detector.update(Duration::from_millis(90), FAR), None);
    }

    #[test]
    fn a_waiting_double_tap_can_still_become_something_else() {
        let run = |steps: &[(u64, Option<(i32, i32)>)]| {
            let mut detector = GestureDetector {
                waits: true,
                ..Default::default()
            };
            steps
                .iter()
                .filter_map(|(at, place)| detector.update(Duration::from_millis(*at), *place))
                .collect::<Vec<_>>()
        };
        let tap = [(0, A), (100, None), (250, NEAR_A)];
        let and = |rest: &[_]| run(&[&tap[..], rest].concat());
        assert_eq!(and(&[(300, NEAR_A), (350, None)]), [Tap, DoubleTap]);
        assert_eq!(and(&[(340, FAR), (400, None)]), [Tap, SwipeRight]);
        assert_eq!(
            and(&[(750, A), (900, None)]),
            [Tap, ButtonPressed, ButtonReleased]
        );
        let drag = [
            (0, A),
            (100, Some((180, 220))),
            (200, None),
            (400, A),
            (450, None),
        ];
        assert_eq!(run(&drag), [Tap]);
        let third = [(350, None), (450, A), (500, None)];
        assert_eq!(and(&third), [Tap, DoubleTap, Tap]);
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
        assert!(events(&[(0, A), (100, Some((180, 300))), (200, None)]).is_empty());
        assert!(
            events(&[
                (0, A),
                (200, Some((180, 300))),
                (400, A),
                (900, A),
                (950, None)
            ])
            .is_empty()
        );
    }
}
