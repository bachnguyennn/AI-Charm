//! Turns time and input into one `Face` per frame.
//!
//! Every motion is worked out from the moment it began, so the frame rate does not
//! matter. Each kind of motion has its own random numbers for the same reason.

use core::time::Duration;

use crate::face::{Expression, Eye, Face, Mouth, face};

/// How long the eyes take to change to another expression.
const CHANGE_TIME: f32 = 0.18;
/// Lively expressions go this far past their goal and settle, as a part of the
/// change. 1.4 is about 8 percent.
const BOUNCE: f32 = 1.4;
/// The mouth starts this many seconds after the eyes.
const MOUTH_DELAY: f32 = 0.04;
/// The eyes change to listening at least this fast, because it shows that the
/// microphone is on.
const LISTEN_TIME: f32 = 0.11;
/// How long the background takes to change for sleep, so that it dims gently.
const NIGHT_TIME: f32 = 0.8;
/// Height of a closed eye.
const LID: f32 = 5.0;
const BLINK_TIME: (f32, f32) = (0.09, 0.14);
const SLEEPY_BLINK_TIME: (f32, f32) = (0.17, 0.18);
const BLINK_EVERY: (f32, f32) = (3.5, 6.5);
const DOUBLE_BLINK_CHANCE: f32 = 1.0 / 6.0;
const DOUBLE_BLINK_GAP: (f32, f32) = (0.12, 0.25);

/// The farthest the eyes move to the side.
const GLANCE: f32 = 14.0;
const GLANCE_TIME: f32 = 0.11;
const GLANCE_EVERY: (f32, f32) = (2.0, 5.0);
/// Slow and often, as if it searches for something.
const SEARCH_TIME: f32 = 0.45;
const SEARCH_EVERY: (f32, f32) = (1.2, 2.4);
/// Where glances go, as parts of `GLANCE`. The first is straight ahead and
/// the last is down, which thinking leaves out.
const PLACES: [(f32, f32); 6] = [
    (0.0, 0.0),
    (-1.0, -0.2),
    (1.0, -0.2),
    (-0.7, -1.0),
    (0.7, -1.0),
    (0.4, 1.0),
];
/// Up and down is shorter than left and right.
const GLANCE_HEIGHT: f32 = 0.6;
/// The mouth follows the eyes by this much, as if the head turned a little.
const MOUTH_FOLLOW: f32 = 0.4;
/// While listening the eyes follow a finger only this much, to stay attentive.
const LISTENING_LOOK: f32 = 0.5;

const BREATH_TIME: f32 = 5.0;
/// Up to this many pixels up and down. The mouth moves half as far.
const BREATH: f32 = 2.0;

/// The loudest voice makes the eyes larger by this part and lifts the face by this
/// many pixels.
const VOICE_GROWTH: f32 = 0.2;
const VOICE_LIFT: f32 = 3.0;
const VOICE_SPARK: f32 = 0.4;

/// The width and smile of a completely round mouth while speaking, and how much
/// taller it is, so that it is an "o" and not a flat oval.
const ROUND_MOUTH: (f32, f32) = (34.0, -8.0);
const ROUND_OPEN: f32 = 6.0;
/// From the first to the second loudness the mouth becomes round and the face
/// lifts. A quieter mouth keeps its smile, because a thin round one looks sad.
const ROUND_VOICE: (f32, f32) = (0.1, 0.5);
const LIFT_VOICE: (f32, f32) = (0.5, 1.0);

/// A happy laugh becomes a smile with a slightly open mouth, at this time and size.
const LAUGH_TIME: f32 = 1.0;
const LAUGH_LEFT: f32 = 0.45;

const HOP_TIME: f32 = 0.45;
const HOP: f32 = 4.0;

/// An idle face smiles a little wider for a moment.
const EXTRA_EVERY: (f32, f32) = (20.0, 35.0);
const EXTRA_TIME: f32 = 1.8;
const EXTRA_WIDTH: f32 = 6.0;
const EXTRA_SMILE: f32 = 3.0;

/// A motion that is later than this starts now instead of at its planned time.
const LATE: Duration = Duration::from_millis(500);

/// What the outside world tells the face this frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    /// Loudness from 0.0 to 1.0, already smoothed. The microphone while listening,
    /// the speaker while speaking.
    pub voice: f32,
    /// How round the mouth is while speaking, from 0.0 (bright sounds such as "ee"
    /// and "s") to 1.0 (dark sounds such as "oo").
    pub round: f32,
    /// The microphone is on. The second light in the eyes follows this at once,
    /// without the easing of an expression change.
    pub microphone: bool,
    /// Direction of a finger, from -1.0 to 1.0 each. Positive is right and down.
    pub look: Option<(f32, f32)>,
}

pub struct Animator {
    last: Duration,
    expression: Option<Expression>,
    /// When the expression began.
    began: Duration,
    /// The last face, before blinking.
    shown: Option<Face>,
    /// The face an expression change began with, and when.
    change: Option<(Face, Duration)>,

    blink_random: Random,
    blink_at: Duration,
    blink_time: f32,
    second_blink: bool,

    glance_random: Random,
    glance_at: Duration,
    place: usize,
    gaze: Gaze,
    touched: bool,

    extra_random: Random,
    extra_at: Duration,
}

impl Animator {
    pub fn new(seed: u32) -> Self {
        Self {
            last: Duration::ZERO,
            expression: None,
            began: Duration::ZERO,
            shown: None,
            change: None,
            blink_random: Random::new(seed, 1),
            blink_at: Duration::MAX,
            blink_time: BLINK_TIME.0,
            second_blink: false,
            glance_random: Random::new(seed, 2),
            glance_at: Duration::MAX,
            place: 0,
            gaze: Gaze::default(),
            touched: false,
            extra_random: Random::new(seed, 3),
            extra_at: Duration::MAX,
        }
    }

    pub fn update(&mut self, now: Duration, expression: Expression, input: Input) -> Face {
        if self.expression != Some(expression) || now < self.last {
            self.expression = Some(expression);
            self.began = now;
            self.change = self.shown.map(|face| (face, now));
            // A planned blink stays, or frequent changes would put it off forever.
            let replan = now < self.last
                || self.blink_at == Duration::MAX
                || expression == Expression::Sleeping;
            if replan && now < self.blink_at {
                self.plan_blink(now, expression);
            }
            self.look_ahead(now, expression);
            self.extra_at = after(now, self.extra_random.between(EXTRA_EVERY));
        }
        self.last = now;

        let mut face = face(expression);
        let mut lift = 0.0;
        match expression {
            Expression::Listening => {
                let voice = limit(input.voice, 0.0);
                for eye in &mut face.eyes {
                    eye.width *= 1.0 + VOICE_GROWTH * voice;
                    eye.height *= 1.0 + VOICE_GROWTH * voice;
                }
                lift = VOICE_LIFT * voice;
            }
            Expression::Speaking => {
                let voice = limit(input.voice, 0.0);
                let round = limit(input.round, 0.0) * rise(ROUND_VOICE, voice);
                face.mouth.open = face.mouth.open * voice + ROUND_OPEN * round;
                face.mouth.width = mix(face.mouth.width, ROUND_MOUTH.0, round);
                face.mouth.smile = mix(face.mouth.smile, ROUND_MOUTH.1, round);
                lift = VOICE_LIFT * rise(LIFT_VOICE, voice);
            }
            Expression::Happy => {
                let calm = smooth((since(self.began, now) - LAUGH_TIME) * 2.0);
                face.mouth.open *= mix(1.0, LAUGH_LEFT, calm);
            }
            Expression::Excited => lift = HOP * (0.5 - 0.5 * wave(now, HOP_TIME)),
            Expression::Idle => {
                let extra = self.extra(now);
                face.mouth.width += EXTRA_WIDTH * extra;
                face.mouth.smile += EXTRA_SMILE * extra;
            }
            _ => {}
        }

        let (x, y) = self.look(now, expression, input.look);
        let (x, y) = (x * GLANCE, y * GLANCE * GLANCE_HEIGHT);
        let breath = wave(now, BREATH_TIME) * BREATH;
        for eye in &mut face.eyes {
            eye.x += x;
            eye.y += y + breath - lift;
        }
        face.mouth.x += x * MOUTH_FOLLOW;
        face.mouth.y += y * MOUTH_FOLLOW + breath / 2.0 - lift;

        if let Some((from, start)) = self.change {
            let passed = since(start, now);
            let time = if expression == Expression::Listening {
                LISTEN_TIME
            } else {
                CHANGE_TIME
            };
            let lively = matches!(
                expression,
                Expression::Happy | Expression::Excited | Expression::Surprised
            );
            let ease = |progress| {
                let amount = smooth(progress);
                if lively { bounce(amount) } else { amount }
            };
            let eyes = ease(passed / time);
            let mouth = ease((passed - MOUTH_DELAY) / time);
            let night = smooth(passed / NIGHT_TIME);
            face = blend(&from, &face, eyes, mouth, night);
            if night >= 1.0 {
                self.change = None;
            }
        }
        face.spark = if input.microphone {
            1.0 + VOICE_SPARK * limit(input.voice, 0.0)
        } else {
            0.0
        };
        self.shown = Some(face);

        let open = self.openness(now, expression);
        for eye in &mut face.eyes {
            close(eye, open);
        }
        face
    }

    /// Forgets the face on screen, so that the next one appears without a change.
    pub fn restart(&mut self) {
        self.expression = None;
        self.shown = None;
    }

    /// How open the lids are, from 0.0 to 1.0.
    fn openness(&mut self, now: Duration, expression: Expression) -> f32 {
        if now < self.blink_at {
            return 1.0;
        }
        let progress = since(self.blink_at, now) / self.blink_time;
        if progress < 1.0 {
            // Closes faster than it opens, and rests closed so that a frame shows it.
            return if progress < 0.5 {
                1.0 - smooth(progress / 0.35)
            } else {
                smooth((progress - 0.5) / 0.5)
            };
        }
        let end = on_time(after(self.blink_at, self.blink_time), now);
        self.second_blink =
            !self.second_blink && self.blink_random.between((0.0, 1.0)) < DOUBLE_BLINK_CHANCE;
        self.plan_blink(end, expression);
        1.0
    }

    fn plan_blink(&mut self, from: Duration, expression: Expression) {
        let wait = if self.second_blink {
            DOUBLE_BLINK_GAP
        } else {
            BLINK_EVERY
        };
        self.blink_time = self
            .blink_random
            .between(if expression == Expression::Sleepy {
                SLEEPY_BLINK_TIME
            } else {
                BLINK_TIME
            });
        self.blink_at = if expression == Expression::Sleeping {
            Duration::MAX
        } else {
            after(from, self.blink_random.between(wait))
        };
    }

    /// Where the eyes point, from -1.0 to 1.0 each.
    fn look(
        &mut self,
        now: Duration,
        expression: Expression,
        finger: Option<(f32, f32)>,
    ) -> (f32, f32) {
        let finger = finger.filter(|_| expression != Expression::Sleeping);
        if finger.is_some() != self.touched {
            self.touched = finger.is_some();
            self.look_ahead(now, expression);
        }

        let still = is_still(expression);
        if let Some((x, y)) = finger {
            let part = if expression == Expression::Listening {
                LISTENING_LOOK
            } else {
                1.0
            };
            let to = (limit(x, -1.0) * part, limit(y, -1.0) * part);
            if to != self.gaze.to {
                self.gaze.aim(now, to, GLANCE_TIME);
            }
        } else if now >= self.glance_at && !still {
            let start = on_time(self.glance_at, now);
            let (places, time) = if is_searching(expression) {
                (PLACES.len() - 1, SEARCH_TIME)
            } else {
                (PLACES.len(), GLANCE_TIME)
            };
            self.place = if self.place != 0 && self.glance_random.between((0.0, 1.0)) < 0.5 {
                0
            } else {
                let step = self.glance_random.between((1.0, places as f32)) as usize;
                (self.place + step.min(places - 1)) % places
            };
            let reach = self.glance_random.between((0.75, 1.0));
            let (x, y) = PLACES[self.place];
            self.gaze.aim(start, (x * reach, y * reach), time);
            self.plan_glance(start, expression);
        }
        self.gaze.at(now)
    }

    fn look_ahead(&mut self, now: Duration, expression: Expression) {
        self.place = 0;
        self.gaze.aim(now, PLACES[0], GLANCE_TIME);
        self.plan_glance(now, expression);
    }

    fn plan_glance(&mut self, from: Duration, expression: Expression) {
        let every = if is_searching(expression) {
            SEARCH_EVERY
        } else {
            GLANCE_EVERY
        };
        self.glance_at = after(from, self.glance_random.between(every));
    }

    /// Strength of the small idle surprise, from 0.0 to 1.0.
    fn extra(&mut self, now: Duration) -> f32 {
        if now < self.extra_at {
            return 0.0;
        }
        let progress = since(self.extra_at, now) / EXTRA_TIME;
        if progress >= 1.0 {
            self.extra_at = after(
                on_time(after(self.extra_at, EXTRA_TIME), now),
                self.extra_random.between(EXTRA_EVERY),
            );
            return 0.0;
        }
        smooth(progress * 4.0) * smooth((1.0 - progress) * 3.0)
    }
}

fn is_searching(expression: Expression) -> bool {
    matches!(expression, Expression::Thinking | Expression::Disconnected)
}

/// These expressions keep their eyes in place.
fn is_still(expression: Expression) -> bool {
    matches!(
        expression,
        Expression::Listening | Expression::Surprised | Expression::Sleepy | Expression::Sleeping
    )
}

/// A quick move of the eyes that then holds.
#[derive(Default)]
struct Gaze {
    from: (f32, f32),
    to: (f32, f32),
    start: Duration,
    time: f32,
}

impl Gaze {
    fn at(&self, now: Duration) -> (f32, f32) {
        let left = 1.0 - (since(self.start, now) / self.time.max(0.01)).min(1.0);
        let amount = 1.0 - left * left;
        (
            mix(self.from.0, self.to.0, amount),
            mix(self.from.1, self.to.1, amount),
        )
    }

    fn aim(&mut self, start: Duration, to: (f32, f32), time: f32) {
        *self = Self {
            from: self.at(start),
            to,
            start,
            time,
        };
    }
}

struct Random(u32);

impl Random {
    /// Spreads the seed, because similar seeds would begin with similar numbers.
    fn new(seed: u32, stream: u32) -> Self {
        let mixed = (seed ^ stream.wrapping_mul(0x9E37_79B9)).wrapping_mul(0x85EB_CA6B);
        Self((mixed ^ (mixed >> 15)).max(1))
    }

    /// At least `low`, less than `high`.
    fn between(&mut self, (low, high): (f32, f32)) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        low + (high - low) * ((self.0 >> 8) as f32 / 16_777_216.0)
    }
}

/// Flattens an eye of any shape to a line. The upper lid moves more than the lower.
fn close(eye: &mut Eye, open: f32) {
    let height = mix(eye.height.min(LID), eye.height, open);
    eye.y += (eye.height - height) * 0.2;
    eye.height = height;
    eye.bend *= open;
    eye.tilt *= open;
}

/// From 0.0 to 1.0, a little past it, and back.
fn bounce(amount: f32) -> f32 {
    let left = amount - 1.0;
    1.0 + left * left * ((BOUNCE + 1.0) * left + BOUNCE)
}

fn blend(from: &Face, to: &Face, eyes: f32, mouth: f32, night: f32) -> Face {
    let eye = |a: &Eye, b: &Eye| Eye {
        x: mix(a.x, b.x, eyes),
        y: mix(a.y, b.y, eyes),
        width: mix(a.width, b.width, eyes),
        height: mix(a.height, b.height, eyes),
        bend: mix(a.bend, b.bend, eyes),
        tilt: mix(a.tilt, b.tilt, eyes),
    };
    Face {
        eyes: [
            eye(&from.eyes[0], &to.eyes[0]),
            eye(&from.eyes[1], &to.eyes[1]),
        ],
        mouth: Mouth {
            x: mix(from.mouth.x, to.mouth.x, mouth),
            y: mix(from.mouth.y, to.mouth.y, mouth),
            width: mix(from.mouth.width, to.mouth.width, mouth),
            smile: mix(from.mouth.smile, to.mouth.smile, mouth),
            open: mix(from.mouth.open, to.mouth.open, mouth),
            tilt: mix(from.mouth.tilt, to.mouth.tilt, mouth),
        },
        blush: mix(from.blush, to.blush, mouth),
        spark: to.spark,
        night: mix(from.night, to.night, night),
    }
}

/// Exactly `from` at 0.0 and exactly `to` at 1.0.
fn mix(from: f32, to: f32, amount: f32) -> f32 {
    from * (1.0 - amount) + to * amount
}

/// Eases in and out between 0.0 and 1.0.
fn smooth(progress: f32) -> f32 {
    let progress = progress.clamp(0.0, 1.0);
    progress * progress * (3.0 - 2.0 * progress)
}

/// From 0.0 at `low` to 1.0 at `high`, with a soft start and end.
fn rise((low, high): (f32, f32), value: f32) -> f32 {
    smooth((value - low) / (high - low))
}

/// Close to a sine from -1.0 to 1.0, without the `f64` work of `libm::sinf`.
fn wave(now: Duration, period: f32) -> f32 {
    let period = (period * 1e6) as u64;
    let turn = (now.as_micros() as u64 % period) as f32 / period as f32;
    let x = 2.0 * turn - 1.0;
    -4.0 * x * (1.0 - x.abs())
}

/// Keeps outside values between `low` and 1.0. A broken number becomes 0.0.
fn limit(value: f32, low: f32) -> f32 {
    if value.is_finite() {
        value.clamp(low, 1.0)
    } else {
        0.0
    }
}

fn since(start: Duration, now: Duration) -> f32 {
    now.saturating_sub(start).as_secs_f32()
}

fn after(start: Duration, seconds: f32) -> Duration {
    start.saturating_add(Duration::from_secs_f32(seconds))
}

fn on_time(planned: Duration, now: Duration) -> Duration {
    if now.saturating_sub(planned) > LATE {
        now
    } else {
        planned
    }
}

#[cfg(test)]
mod tests {
    use super::{face as rest, *};
    use crate::studio::EXPRESSIONS;

    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    fn step(animator: &mut Animator, now: Duration, expression: Expression) -> Face {
        let input = Input {
            microphone: expression == Expression::Listening,
            ..Input::default()
        };
        animator.update(now, expression, input)
    }

    /// The first face of a new animator, so nothing but the input moves it.
    fn speak(voice: f32, round: f32) -> Face {
        let input = Input {
            voice,
            round,
            ..Input::default()
        };
        Animator::new(8).update(ms(0), Expression::Speaking, input)
    }

    /// Words with pauses, loud and quiet, dark and bright.
    fn speech(now: Duration) -> Input {
        Input {
            voice: (wave(now, 0.36) + wave(now, 2.3)).clamp(0.0, 1.0),
            round: 0.5 + 0.5 * wave(now, 1.3),
            ..Input::default()
        }
    }

    fn numbers(face: &Face) -> Vec<f32> {
        let mouth = &face.mouth;
        let eyes = face.eyes.iter();
        eyes.flat_map(|e| [e.x, e.y, e.width, e.height, e.bend, e.tilt])
            .chain([mouth.x, mouth.y, mouth.width, mouth.smile, mouth.open])
            .chain([mouth.tilt, face.blush, face.spark, face.night])
            .collect()
    }

    fn difference(a: &Face, b: &Face) -> f32 {
        let pairs = numbers(a).into_iter().zip(numbers(b));
        pairs.fold(0.0, |most: f32, (a, b)| {
            assert!((a - b).is_finite());
            most.max((a - b).abs())
        })
    }

    /// Start and length of every blink in milliseconds, sampled every millisecond.
    fn blinks(expression: Expression, minutes: u64) -> Vec<(u64, u64)> {
        let mut animator = Animator::new(7);
        let mut found = Vec::new();
        let mut start = None;
        for now in 0..minutes * 60_000 {
            let closed = step(&mut animator, ms(now), expression).eyes[0].height
                < rest(expression).eyes[0].height;
            match (closed, start) {
                (true, None) => start = Some(now),
                (false, Some(begin)) => {
                    found.push((begin, now - begin));
                    start = None;
                }
                _ => {}
            }
        }
        found
    }

    #[test]
    fn motion_depends_only_on_the_seed() {
        let run = |seed| -> Vec<Face> {
            let mut animator = Animator::new(seed);
            (0..1_800)
                .map(|n| step(&mut animator, ms(n * 16), Expression::Idle))
                .collect()
        };
        assert_eq!(run(1), run(1));
        assert_ne!(run(1), run(2));
        assert_ne!(run(0), run(1));
    }

    #[test]
    fn blinks_keep_their_length_and_distance_and_sometimes_double() {
        let blinks = blinks(Expression::Idle, 8);
        let mut doubles = 0;
        for (_, length) in &blinks {
            assert!((85..=181).contains(length), "{length} ms");
        }
        for pair in blinks.windows(2) {
            let wait = pair[1].0 - (pair[0].0 + pair[0].1);
            if wait < 1_000 {
                assert!((119..=256).contains(&wait), "{wait} ms");
                doubles += 1;
            } else {
                assert!((2_999..=7_006).contains(&wait), "{wait} ms");
            }
        }
        assert!(doubles > 3 && doubles * 3 < blinks.len(), "{doubles}");
    }

    #[test]
    fn a_blink_flattens_open_and_smiling_eyes() {
        for expression in [Expression::Idle, Expression::Happy] {
            let mut animator = Animator::new(3);
            let flat = (0..10_000)
                .map(|now| step(&mut animator, ms(now), expression).eyes[0])
                .min_by(|a, b| a.height.total_cmp(&b.height))
                .unwrap();
            assert_eq!((flat.height, flat.bend), (LID, 0.0));
        }
    }

    #[test]
    fn an_interrupted_change_continues_from_the_face_on_screen() {
        let mut animator = Animator::new(5);
        let mut now = 0;
        // Changes every 90 ms, before any of them can finish.
        for round in 0..600 {
            let expression = EXPRESSIONS[round % 13].0;
            let mut before = step(&mut animator, ms(now), expression);
            for _ in 0..90 {
                now += 1;
                let face = step(&mut animator, ms(now), expression);
                assert!(difference(&before, &face) < 2.0);
                before = face;
            }
            let mut next = step(&mut animator, ms(now), EXPRESSIONS[(round + 1) % 13].0);
            next.spark = before.spark; // switches at once
            assert!(difference(&before, &next) < 0.001);
        }
    }

    #[test]
    fn a_change_ends_on_the_target_within_300_ms() {
        for (expression, _) in EXPRESSIONS {
            let mut animator = Animator::new(5);
            step(&mut animator, ms(0), Expression::Idle);
            step(&mut animator, ms(1), expression);
            let early = step(&mut animator, ms(31), expression);
            let smile = rest(Expression::Idle).mouth.smile;
            assert!((early.mouth.smile - smile).abs() < 0.001);
            let face = step(&mut animator, ms(301), expression);
            let mut target = rest(expression);
            target.night = face.night;
            if expression == Expression::Speaking {
                target.mouth.open = 0.0; // silent
            }
            let hop = if expression == Expression::Excited {
                HOP
            } else {
                0.0
            };
            assert!(difference(&face, &target) <= BREATH + hop);
            assert_eq!(face.eyes[0].height, target.eyes[0].height);
            let face = step(&mut animator, ms(802), expression);
            assert_eq!(face.night, rest(expression).night);
        }
    }

    #[test]
    fn listening_shows_within_150_ms() {
        let mut animator = Animator::new(5);
        step(&mut animator, ms(0), Expression::Idle);
        step(&mut animator, ms(1), Expression::Listening);
        let face = step(&mut animator, ms(152), Expression::Listening);
        let target = rest(Expression::Listening);
        assert_eq!(face.eyes[0].height, target.eyes[0].height);
        assert_eq!(face.mouth.smile, target.mouth.smile);
    }

    #[test]
    fn the_microphone_light_switches_at_once() {
        let mut animator = Animator::new(5);
        for now in 0..1_000 {
            let on = now / 50 % 2 == 1;
            let expression = [Expression::Thinking, Expression::Listening][usize::from(on)];
            let input = Input {
                microphone: on,
                ..Input::default()
            };
            let face = animator.update(ms(now), expression, input);
            assert_eq!(face.spark, f32::from(u8::from(on)));
        }
    }

    #[test]
    fn a_restart_shows_the_new_face_at_once() {
        let mut animator = Animator::new(5);
        step(&mut animator, ms(0), Expression::Sleeping);
        step(&mut animator, ms(5), Expression::Idle);
        animator.restart();
        let face = step(&mut animator, ms(6), Expression::Happy);
        assert!(difference(&face, &rest(Expression::Happy)) <= BREATH);
        assert_eq!(face.night, 0.0);
    }

    #[test]
    fn frequent_changes_do_not_stop_blinking() {
        let mut animator = Animator::new(3);
        let mut blinks = 0;
        let mut open = true;
        for now in (0..30_000).step_by(16) {
            let expression = [Expression::Idle, Expression::Listening][now / 2000 % 2];
            let height = step(&mut animator, ms(now as u64), expression).eyes[0].height;
            blinks += usize::from(open && height < 12.0);
            open = height >= 12.0;
        }
        assert!(blinks >= 4, "{blinks}");
    }

    #[test]
    fn eyes_follow_a_jumping_finger_smoothly() {
        let mut animator = Animator::new(1);
        let target = rest(Expression::Idle);
        let mut before = target.eyes[0].x;
        for now in (0..2000).step_by(16) {
            let side = if now < 1000 { -1.0 } else { 1.0 };
            let input = Input {
                look: Some((side, 0.0)),
                ..Input::default()
            };
            let x = animator.update(ms(now), Expression::Idle, input).eyes[0].x;
            assert!((x - before).abs() < 10.0);
            before = x;
        }
        assert!((before - target.eyes[0].x - GLANCE).abs() < 0.1);
    }

    #[test]
    fn frame_rate_does_not_matter() {
        for (expression, name) in EXPRESSIONS {
            let mut slow = Animator::new(11);
            let mut fast = Animator::new(11);
            for frame in 0..3_600_u64 {
                let now = Duration::from_micros(frame * 16_667);
                let expression = if frame < 60 {
                    Expression::Idle
                } else {
                    expression
                };
                let face = step(&mut fast, now, expression);
                if frame % 2 == 0 {
                    let other = step(&mut slow, now, expression);
                    // A change starts from the last face shown, one frame older.
                    let limit = if (60..80).contains(&frame) { 2.5 } else { 0.01 };
                    assert!(difference(&face, &other) < limit, "{name} {frame}");
                }
            }
        }
    }

    #[test]
    fn strange_times_and_inputs_are_safe() {
        let day = 86_400_000;
        let times = [
            5_000,
            5_000,
            day,
            day + 16,
            40,
            40,
            0,
            20_000,
            19_990,
            u64::MAX,
        ];
        let broken = Input {
            voice: f32::NAN,
            round: f32::NAN,
            microphone: true,
            look: Some((f32::INFINITY, f32::NAN)),
        };
        for (expression, _) in EXPRESSIONS {
            let mut animator = Animator::new(9);
            for now in times.map(ms).into_iter().chain([Duration::MAX, ms(1)]) {
                for input in [Input::default(), broken] {
                    let face = animator.update(now, expression, input);
                    assert!(numbers(&face).iter().all(|n| n.is_finite()));
                    assert!(difference(&face, &rest(expression)) < 30.0);
                }
            }
        }

        // After the clock went back, blinking goes on.
        let mut animator = Animator::new(9);
        step(&mut animator, ms(day), Expression::Idle);
        let blinked = (0..10_000)
            .any(|now| step(&mut animator, ms(now), Expression::Idle).eyes[0].height < 20.0);
        assert!(blinked);
    }

    #[test]
    fn sleeping_only_breathes() {
        let mut animator = Animator::new(2);
        step(&mut animator, ms(0), Expression::Idle);
        let target = rest(Expression::Sleeping);
        for now in (1..180_000).step_by(16) {
            let input = Input {
                voice: 1.0,
                look: Some((1.0, 1.0)),
                ..Input::default()
            };
            let mut face = animator.update(ms(now), Expression::Sleeping, input);
            if now > 801 {
                let down = face.mouth.y - target.mouth.y;
                assert!(down.abs() <= BREATH / 2.0 + 0.001);
                face.mouth.y -= down;
                face.eyes[0].y -= down * 2.0;
                face.eyes[1].y -= down * 2.0;
                assert!(difference(&face, &target) < 0.001);
            }
        }
    }

    #[test]
    fn listening_is_still_until_a_voice_comes() {
        let target = rest(Expression::Listening);
        let mut quiet = Animator::new(4);
        let mut loud = Animator::new(4);
        for now in (0..120_000).step_by(16) {
            let silent = step(&mut quiet, ms(now), Expression::Listening);
            assert_eq!(silent.eyes[0].x, target.eyes[0].x);
            assert_eq!(silent.mouth.x, target.mouth.x);
            assert!((silent.mouth.y - target.mouth.y).abs() <= 1.251);

            let input = Input {
                voice: 5.0, // more than allowed
                microphone: true,
                ..Input::default()
            };
            let heard = loud.update(ms(now), Expression::Listening, input);
            let growth = heard.eyes[0].width / silent.eyes[0].width;
            assert!((growth - 1.0 - VOICE_GROWTH).abs() < 0.001);
            assert!((silent.mouth.y - heard.mouth.y - VOICE_LIFT).abs() < 0.001);
        }
    }

    #[test]
    fn eyes_stay_within_reach_and_never_repeat_a_place() {
        for (expression, _) in EXPRESSIONS {
            let target = rest(expression);
            let mut animator = Animator::new(6);
            let mut place = animator.place;
            let mut glance_at = Duration::ZERO;
            let mut glances = 0;
            for now in (0..240_000).step_by(16) {
                let input = Input {
                    voice: 1.0,
                    look: (now > 200_000).then_some((9.0, -9.0)),
                    ..Input::default()
                };
                let face = animator.update(ms(now), expression, input);
                let (eye, home) = (face.eyes[0], target.eyes[0]);
                let side = (eye.x - home.x).abs();
                let up = GLANCE * GLANCE_HEIGHT + BREATH + VOICE_LIFT.max(HOP);
                let lid = (home.height - eye.height).max(0.0) * 0.2;
                assert!(side <= GLANCE + 0.001);
                assert!((eye.y - home.y).abs() <= up + lid + 0.001);
                assert!((face.mouth.x - target.mouth.x).abs() <= side * MOUTH_FOLLOW + 0.001);
                if now < 200_000 && animator.glance_at != glance_at {
                    glance_at = animator.glance_at;
                    glances += 1;
                    assert!(glances == 1 || animator.place != place);
                    place = animator.place;
                }
            }
            assert_eq!(glances > 20, !is_still(expression));
        }
    }

    #[test]
    fn the_mouth_opens_with_the_loudness_and_rounds_with_dark_sounds() {
        let resting = rest(Expression::Speaking).mouth;
        assert_eq!(speak(0.0, 0.0).mouth.open, 0.0);
        assert_eq!(speak(0.0, 1.0), speak(0.0, 0.0));
        for round in [0.0, 0.5, 1.0] {
            let mut before = speak(0.0, round);
            for step in 1..=100 {
                let face = speak(step as f32 / 100.0, round);
                assert!(face.mouth.open > before.mouth.open);
                assert!(difference(&before, &face) < 1.0); // no pop
                before = face;
            }
            assert_eq!(before.mouth.open, resting.open + ROUND_OPEN * round);
        }

        let (wide, dark) = (speak(0.5, 0.0).mouth, speak(0.5, 1.0).mouth);
        assert_eq!((wide.width, wide.smile), (resting.width, resting.smile));
        assert_eq!((dark.width, dark.smile), ROUND_MOUTH);

        // Only loud speech lifts the face.
        assert_eq!(speak(0.5, 0.0).eyes, speak(0.0, 0.0).eyes);
        let lift = speak(0.0, 0.0).eyes[0].y - speak(1.0, 0.0).eyes[0].y;
        assert!((lift - VOICE_LIFT).abs() < 0.001);
    }

    #[test]
    fn a_pause_closes_the_mouth_while_blinking_goes_on() {
        let run = |every: usize| -> Vec<Face> {
            let mut animator = Animator::new(8);
            let frames = (0..3_600_u64).step_by(every);
            frames
                .map(|frame| {
                    let now = Duration::from_micros(frame * 16_667);
                    animator.update(now, Expression::Speaking, speech(now))
                })
                .collect()
        };
        let (fast, slow) = (run(1), run(2));
        let mut blinks = 0;
        for (frame, face) in fast.iter().enumerate() {
            let input = speech(Duration::from_micros(frame as u64 * 16_667));
            assert_eq!(face.mouth.open == 0.0, input.voice == 0.0);
            blinks += usize::from(face.eyes[0].height < 12.0);
            if frame % 2 == 0 {
                assert!(difference(face, &slow[frame / 2]) < 0.01, "{frame}");
            }
        }
        assert!(blinks >= 8, "{blinks}");
    }

    #[test]
    fn an_open_mouth_becomes_the_happy_smile_without_a_jump() {
        for round in [0.0, 1.0] {
            let mut animator = Animator::new(8);
            let input = Input {
                voice: 1.0,
                round,
                ..Input::default()
            };
            let mut before = animator.update(ms(0), Expression::Speaking, input);
            for now in 1..=300 {
                let face = step(&mut animator, ms(now), Expression::Happy);
                assert!(difference(&before, &face) < 1.0, "{now}");
                before = face;
            }
            assert!(difference(&before, &rest(Expression::Happy)) <= BREATH);
        }
    }

    #[test]
    fn broken_loudness_and_roundness_are_safe() {
        let quiet = speak(0.0, 0.0);
        for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -5.0] {
            assert_eq!(speak(bad, bad), quiet);
            assert_eq!(speak(0.5, bad), speak(0.5, 0.0));
        }
        assert_eq!(speak(5.0, 5.0), speak(1.0, 1.0));
    }

    #[test]
    fn idle_smiles_rarely() {
        let mut animator = Animator::new(8);
        let mut starts = Vec::new();
        let mut before = false;
        for now in (0..300_000).step_by(16) {
            let wide = step(&mut animator, ms(now), Expression::Idle).mouth.width > 73.0;
            if wide && !before {
                starts.push(now);
            }
            before = wide;
        }
        assert!(starts.len() > 5);
        assert!(starts.windows(2).all(|pair| pair[1] - pair[0] >= 20_000));
    }
}
