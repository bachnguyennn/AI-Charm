//! The pages beside the face: a clock, and a timer for studying.

use crate::event::CharmEvent;
use crate::lettering::Screen;
use core::time::Duration;

/// Eastern time in Canada and the United States, without daylight saving time.
/// shortcut: one time zone; let setup ask the phone for it before BMO travels.
const ZONE_HOURS: i64 = -5;
const STUDY_TIME: Duration = Duration::from_secs(25 * 60);

#[derive(Debug, PartialEq)]
struct Local {
    month: usize,
    day: i64,
    /// 0 is Sunday.
    weekday: i64,
    hour: i64,
    minute: i64,
}

/// `unix` is in seconds since 1970.
fn local(unix: i64) -> Local {
    let standard = at(unix + ZONE_HOURS * 3600);
    // The last Sunday, today included. Before the first one of the month it is below 1.
    let sunday = standard.day - standard.weekday;
    let is_today = standard.weekday == 0;
    // From 2:00 on the second Sunday in March to 2:00 on the first one in November, which
    // is 1:00 without daylight saving time.
    let is_summer = match standard.month {
        4..=10 => true,
        3 => sunday >= 8 && !(is_today && sunday <= 14 && standard.hour < 2),
        11 => sunday < 1 || (is_today && sunday <= 7 && standard.hour < 1),
        _ => false,
    };
    if is_summer {
        at(unix + (ZONE_HOURS + 1) * 3600)
    } else {
        standard
    }
}

/// The opposite of `protocol::unix_time`.
fn at(seconds: i64) -> Local {
    let days = seconds.div_euclid(86_400);
    let second = seconds.rem_euclid(86_400);
    // Years that begin in March have the leap day at the end. They repeat after 400.
    let day = (days + 719_468).rem_euclid(146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    Local {
        month: (month + 2) as usize % 12 + 1,
        day: day - (153 * month + 2) / 5 + 1,
        // 1970 began on a Thursday.
        weekday: (days + 4).rem_euclid(7),
        hour: second / 3600,
        minute: second / 60 % 60,
    }
}

/// Counts down only while it runs.
struct Timer {
    left: Duration,
    /// When it began to run with `left`.
    started_at: Option<Duration>,
}

impl Timer {
    const FULL: Self = Self {
        left: STUDY_TIME,
        started_at: None,
    };

    fn left(&self, now: Duration) -> Duration {
        let ran = self
            .started_at
            .map_or(Duration::ZERO, |started_at| now.saturating_sub(started_at));
        self.left.saturating_sub(ran)
    }

    fn start_or_pause(&mut self, now: Duration) {
        self.left = self.left(now);
        self.started_at = self.started_at.is_none().then_some(now);
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Page {
    Face,
    Clock,
    Timer,
}

pub struct Pages {
    page: Page,
    timer: Timer,
}

impl Pages {
    pub const fn new() -> Self {
        Self {
            page: Page::Face,
            timer: Timer::FULL,
        }
    }

    /// Tells whether `event` was for a page. Only for an idle Tick.
    pub fn handle(&mut self, event: CharmEvent, now: Duration) -> bool {
        use Page::*;
        match (event, self.page) {
            (CharmEvent::SwipeLeft, Face) | (CharmEvent::SwipeRight, Timer) => self.page = Clock,
            (CharmEvent::SwipeLeft, Clock) | (CharmEvent::SwipeRight, Face) => self.page = Timer,
            (CharmEvent::SwipeLeft, Timer) | (CharmEvent::SwipeRight, Clock) => self.page = Face,
            (CharmEvent::Tap, Timer) => self.timer.start_or_pause(now),
            // Its first tap has just started or paused it.
            (CharmEvent::DoubleTap, Timer) => self.timer = self::Timer::FULL,
            _ => return false,
        }
        true
    }

    /// The timer goes on.
    pub fn show_face(&mut self) {
        self.page = Page::Face;
    }

    /// True once when the time is over. Then the face is there to celebrate.
    pub fn is_over(&mut self, now: Duration) -> bool {
        let is_over = self.timer.left(now).is_zero();
        if is_over {
            *self = Self::new();
        }
        is_over
    }

    #[allow(dead_code)] // the desktop has keys instead of gestures
    pub fn is_timer(&self) -> bool {
        self.page == Page::Timer
    }

    /// Tick watches the time with its owner.
    pub fn is_studying(&self) -> bool {
        self.page == Page::Timer && self.timer.started_at.is_some()
    }

    /// What to show below a small face, or `None` for the normal face. `unix` is in
    /// seconds since 1970, if known.
    pub fn screen(&self, now: Duration, unix: Option<i64>) -> Option<Screen> {
        match self.page {
            Page::Face => None,
            Page::Clock => Some(unix.map_or(
                Screen {
                    time: *b"--:--",
                    label: *b"NO TIME YET ",
                    bar: None,
                },
                |unix| clock(&local(unix)),
            )),
            Page::Timer => {
                let left = self.timer.left(now);
                let seconds = left.as_millis().div_ceil(1000) as i64;
                Some(Screen {
                    time: digits(seconds / 60, seconds % 60),
                    label: if self.timer.started_at.is_some() {
                        *b"FOCUS       "
                    } else if left == STUDY_TIME {
                        *b"TAP TO START"
                    } else {
                        *b"PAUSED      "
                    },
                    bar: Some(1.0 - left.as_secs_f32() / STUDY_TIME.as_secs_f32()),
                })
            }
        }
    }
}

fn clock(time: &Local) -> Screen {
    const DAYS: &[u8; 21] = b"SUNMONTUEWEDTHUFRISAT";
    const MONTHS: &[u8; 36] = b"JANFEBMARAPRMAYJUNJULAUGSEPOCTNOVDEC";
    let mut label = [b' '; 12];
    label[..3].copy_from_slice(&DAYS[time.weekday as usize * 3..][..3]);
    label[4..7].copy_from_slice(&MONTHS[(time.month - 1) * 3..][..3]);
    let [tens, ones] = two(time.day);
    if tens == b'0' {
        label[8] = ones;
    } else {
        (label[8], label[9]) = (tens, ones);
    }
    let mut digits = digits((time.hour + 11) % 12 + 1, time.minute);
    if digits[0] == b'0' {
        digits[0] = b' ';
    }
    Screen {
        time: digits,
        label,
        bar: None,
    }
}

fn digits(left: i64, right: i64) -> [u8; 5] {
    let ([a, b], [c, d]) = (two(left), two(right));
    [a, b, b':', c, d]
}

fn two(number: i64) -> [u8; 2] {
    [b'0' + (number / 10 % 10) as u8, b'0' + (number % 10) as u8]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::protocol::unix_time;

    const fn minutes(count: u64) -> Duration {
        Duration::from_secs(count * 60)
    }

    fn shown(date: [i32; 3], time: [i32; 3]) -> String {
        let screen = clock(&local(unix_time(date, time)));
        let [time, label] = [&screen.time[..], &screen.label].map(|text| text.trim_ascii());
        format!("{} {}", time.escape_ascii(), label.escape_ascii())
    }

    #[test]
    fn the_clock_knows_dates_and_daylight_saving_time() {
        assert_eq!(shown([2027, 1, 1], [20, 5, 0]), "3:05 FRI JAN 1");
        // Another day and year than in London.
        assert_eq!(shown([2027, 1, 1], [4, 59, 59]), "11:59 THU DEC 31");
        assert_eq!(shown([2027, 1, 1], [5, 0, 0]), "12:00 FRI JAN 1");
        assert_eq!(shown([2027, 7, 4], [16, 30, 0]), "12:30 SUN JUL 4");
        assert_eq!(shown([2028, 2, 29], [17, 0, 0]), "12:00 TUE FEB 29");
        // The clock jumps from 2:00 to 3:00 and later from 2:00 back to 1:00.
        assert_eq!(shown([2027, 3, 14], [6, 59, 0]), "1:59 SUN MAR 14");
        assert_eq!(shown([2027, 3, 14], [7, 0, 0]), "3:00 SUN MAR 14");
        assert_eq!(shown([2027, 11, 7], [5, 59, 0]), "1:59 SUN NOV 7");
        assert_eq!(shown([2027, 11, 7], [6, 0, 0]), "1:00 SUN NOV 7");
        // Around those Sundays, also when the month begins with one.
        assert_eq!(shown([2027, 3, 13], [17, 0, 0]), "12:00 SAT MAR 13");
        assert_eq!(shown([2027, 3, 15], [16, 0, 0]), "12:00 MON MAR 15");
        assert_eq!(shown([2026, 3, 7], [17, 0, 0]), "12:00 SAT MAR 7");
        assert_eq!(shown([2026, 3, 8], [16, 0, 0]), "12:00 SUN MAR 8");
        assert_eq!(shown([2026, 11, 1], [17, 0, 0]), "12:00 SUN NOV 1");
        assert_eq!(shown([2027, 11, 6], [16, 0, 0]), "12:00 SAT NOV 6");
        assert_eq!(shown([2027, 11, 8], [17, 0, 0]), "12:00 MON NOV 8");
    }

    #[test]
    fn every_day_follows_the_one_before() {
        let start = unix_time([1999, 12, 31], [0, 0, 0]);
        let mut last = at(start - 1);
        for day in 0..50_000 {
            let today = at(start + day * 86_400);
            assert_eq!(today.weekday, (last.weekday + 1) % 7);
            assert!(today.day == last.day + 1 || (today.day == 1 && last.day >= 28));
            assert!(today.month == last.month || today.day == 1);
            last = today;
        }
        assert_eq!(last, at(unix_time([2136, 11, 21], [0, 0, 0])));
    }

    #[test]
    fn swipes_go_around_the_pages_both_ways() {
        let mut pages = Pages::new();
        for (event, seen) in [
            (
                CharmEvent::SwipeLeft,
                [Page::Clock, Page::Timer, Page::Face],
            ),
            (
                CharmEvent::SwipeRight,
                [Page::Timer, Page::Clock, Page::Face],
            ),
        ] {
            for page in seen {
                assert!(pages.handle(event, Duration::ZERO));
                assert_eq!(pages.page, page);
                assert_eq!(
                    pages.screen(Duration::ZERO, None).is_none(),
                    page == Page::Face
                );
            }
        }
        // Everything else on the face is not for the pages.
        for event in [
            CharmEvent::Tap,
            CharmEvent::DoubleTap,
            CharmEvent::ButtonPressed,
        ] {
            assert!(!pages.handle(event, Duration::ZERO));
        }
    }

    #[test]
    fn the_timer_starts_pauses_resets_and_ends_once() {
        let mut pages = Pages::new();
        let text = |pages: &Pages, now| {
            let screen = pages.screen(now, None).unwrap();
            let label = screen.label.trim_ascii().escape_ascii().to_string();
            (screen.time.escape_ascii().to_string(), label)
        };
        let is = |time: &str, label: &str| (time.to_owned(), label.to_owned());
        pages.handle(CharmEvent::SwipeRight, minutes(0));
        assert_eq!(text(&pages, minutes(50)), is("25:00", "TAP TO START"));

        pages.handle(CharmEvent::Tap, minutes(60));
        assert!(pages.is_studying());
        let soon = minutes(60) + Duration::from_millis(900);
        assert_eq!(text(&pages, soon), is("25:00", "FOCUS"));
        assert_eq!(text(&pages, minutes(70)), is("15:00", "FOCUS"));
        pages.handle(CharmEvent::Tap, minutes(70));
        assert!(!pages.is_studying());
        assert_eq!(text(&pages, minutes(500)), is("15:00", "PAUSED"));
        assert!(!pages.is_over(minutes(500)));

        // It goes on behind the face.
        pages.handle(CharmEvent::Tap, minutes(500));
        pages.show_face();
        assert!(!pages.is_over(minutes(515) - Duration::from_millis(1)));
        assert!(pages.is_over(minutes(515)));
        assert!(!pages.is_over(minutes(600)));

        pages.handle(CharmEvent::SwipeRight, minutes(600));
        pages.handle(CharmEvent::Tap, minutes(600));
        pages.handle(CharmEvent::DoubleTap, minutes(600));
        assert_eq!(text(&pages, minutes(601)), is("25:00", "TAP TO START"));
    }
}
