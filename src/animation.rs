use core::time::Duration;

const MIN_BLINK_INTERVAL_MS: u64 = 3_000;
const BLINK_INTERVAL_RANGE_MS: u64 = 4_001;
const MIN_BLINK_DURATION_MS: u64 = 120;
const BLINK_DURATION_RANGE_MS: u64 = 101;

pub struct BlinkAnimator {
    next_blink_at: Duration,
    blink_started_at: Option<Duration>,
    blink_duration: Duration,
    random_state: u32,
}

impl BlinkAnimator {
    pub fn new(seed: u32) -> Self {
        let mut animator = Self {
            next_blink_at: Duration::ZERO,
            blink_started_at: None,
            blink_duration: Duration::ZERO,
            random_state: seed.max(1),
        };
        animator.schedule_next_blink(Duration::ZERO);
        animator
    }

    pub fn update(&mut self, now: Duration) -> f32 {
        if let Some(started_at) = self.blink_started_at {
            let elapsed = now.saturating_sub(started_at);
            if elapsed >= self.blink_duration {
                self.blink_started_at = None;
                self.schedule_next_blink(now);
                return 1.0;
            }

            let progress = elapsed.as_secs_f32() / self.blink_duration.as_secs_f32();
            return if progress < 0.5 {
                1.0 - progress * 2.0
            } else {
                (progress - 0.5) * 2.0
            };
        }

        if now >= self.next_blink_at {
            self.blink_started_at = Some(now);
            self.blink_duration = Duration::from_millis(
                MIN_BLINK_DURATION_MS
                    + u64::from(self.next_random() % BLINK_DURATION_RANGE_MS as u32),
            );
        }

        1.0
    }

    fn schedule_next_blink(&mut self, now: Duration) {
        let interval =
            MIN_BLINK_INTERVAL_MS + u64::from(self.next_random() % BLINK_INTERVAL_RANGE_MS as u32);
        self.next_blink_at = now + Duration::from_millis(interval);
    }

    fn next_random(&mut self) -> u32 {
        let mut value = self.random_state;
        value ^= value << 13;
        value ^= value >> 17;
        value ^= value << 5;
        self.random_state = value;
        value
    }
}

#[cfg(test)]
mod tests {
    use super::BlinkAnimator;
    use std::time::Duration;

    #[test]
    fn blink_openness_changes_over_time_without_sleeping() {
        let mut animator = BlinkAnimator::new(1);

        assert_eq!(animator.update(Duration::ZERO), 1.0);

        let blink_start = Duration::from_secs(8);
        assert_eq!(animator.update(blink_start), 1.0);
        assert_eq!(
            animator.update(blink_start + animator.blink_duration / 2),
            0.0
        );
        assert_eq!(animator.update(blink_start + animator.blink_duration), 1.0);
    }

    #[test]
    fn blink_intervals_and_durations_stay_within_configured_ranges() {
        let mut animator = BlinkAnimator::new(42);

        assert!((3_000..=7_000).contains(&animator.next_blink_at.as_millis()));

        animator.update(Duration::from_secs(8));

        assert!((120..=220).contains(&animator.blink_duration.as_millis()));
    }
}
