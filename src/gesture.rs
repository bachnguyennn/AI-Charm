use core::time::Duration;

const MAX_TAP_TIME: Duration = Duration::from_millis(300);
const MAX_GAP: Duration = Duration::from_millis(400);
const MAX_DISTANCE: i32 = 60;

type Touch = (Duration, (i32, i32));

/// Detects two quick taps close together. Call `update` once per frame.
#[derive(Default)]
pub struct DoubleTapDetector {
    pressed: Option<Touch>,
    last_tap: Option<Touch>,
}

impl DoubleTapDetector {
    /// Returns true on the frame where the second tap touches the screen.
    pub fn update(&mut self, now: Duration, position: Option<(i32, i32)>) -> bool {
        match (self.pressed, position) {
            (None, Some((x, y))) => {
                self.pressed = Some((now, (x, y)));
                self.last_tap
                    .take()
                    .is_some_and(|(ended_at, (last_x, last_y))| {
                        now.saturating_sub(ended_at) <= MAX_GAP
                            && (x - last_x).abs() <= MAX_DISTANCE
                            && (y - last_y).abs() <= MAX_DISTANCE
                    })
            }
            (Some((started_at, start)), None) => {
                self.pressed = None;
                self.last_tap =
                    (now.saturating_sub(started_at) <= MAX_TAP_TIME).then_some((now, start));
                false
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::DoubleTapDetector;
    use std::time::Duration;

    /// Each step is a time in ms and the touched position, if any.
    fn detections(steps: &[(u64, Option<(i32, i32)>)]) -> Vec<u64> {
        let mut detector = DoubleTapDetector::default();
        steps
            .iter()
            .filter(|(at, position)| detector.update(Duration::from_millis(*at), *position))
            .map(|(at, _)| *at)
            .collect()
    }

    const A: Option<(i32, i32)> = Some((180, 180));
    const NEAR_A: Option<(i32, i32)> = Some((200, 170));
    const FAR: Option<(i32, i32)> = Some((300, 180));

    #[test]
    fn two_quick_taps_are_detected_once_on_the_second_press() {
        let steps = [(0, A), (50, A), (100, None), (250, NEAR_A), (270, NEAR_A)];
        assert_eq!(detections(&steps), [250]);
    }

    #[test]
    fn single_slow_and_distant_taps_are_ignored() {
        assert!(detections(&[(0, A), (100, None), (2000, None)]).is_empty());
        assert!(detections(&[(0, A), (100, None), (501, A)]).is_empty());
        assert!(detections(&[(0, A), (100, None), (250, FAR)]).is_empty());
    }

    #[test]
    fn a_long_press_does_not_count_as_the_first_tap() {
        assert!(detections(&[(0, A), (301, None), (400, A)]).is_empty());
    }
}
