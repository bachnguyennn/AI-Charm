//! Sound measurements. The firmware feeds in the samples; nothing here keeps them.

/// Amplitudes where 1.0 is digital full scale.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Loudness {
    pub rms: f32,
    pub peak: f32,
}

const QUIETEST_DBFS: f32 = -120.0;

/// Removes rumble below about 200 Hz and any constant offset. Room and handling
/// noise is mostly there, and voices are still clear without it.
#[derive(Clone, Copy, Default)]
pub struct HighPass {
    stages: [(f32, f32); 2],
}

impl HighPass {
    const KEEP: f32 = 0.927; // for 16 kHz

    pub fn apply(&mut self, sample: f32) -> f32 {
        self.stages
            .iter_mut()
            .fold(sample, |input, (last_input, output)| {
                *output = Self::KEEP * (*output + input - *last_input);
                *last_input = input;
                *output
            })
    }
}

/// Measures samples between -1.0 and 1.0.
pub fn measure(samples: impl Iterator<Item = f32>) -> Loudness {
    let (mut count, mut squares, mut peak) = (0u32, 0.0f32, 0.0f32);
    for sample in samples {
        count += 1;
        squares += sample * sample;
        peak = peak.max(sample.abs());
    }
    Loudness {
        rms: libm::sqrtf(squares / count.max(1) as f32),
        peak,
    }
}

/// Decibels relative to full scale: 0 is the loudest possible, silence is -120.
/// A full-scale sine wave has an RMS of -3 dBFS.
pub fn dbfs(amplitude: f32) -> f32 {
    if amplitude <= 0.0 {
        return QUIETEST_DBFS;
    }
    (20.0 * libm::log10f(amplitude)).max(QUIETEST_DBFS)
}

// Tuned for one update per 16 ms block.
const SETTLING_BLOCKS: u32 = 6; // both microphones wake up within about 50 ms
const CALIBRATION_BLOCKS: u32 = 16;
const FLOOR_FALL: f32 = 0.2;
const FLOOR_RISE_DB: f32 = 0.05; // 3 dB per second, slower than a pause in speech
const AVERAGING: f32 = 0.4; // steadier than single blocks
const GATE_DB: f32 = 6.0;
const RANGE_DB: f32 = 18.0;
const ATTACK: f32 = 0.35;
const RELEASE: f32 = 0.1;

/// Turns loudness into a smooth voice level that ignores background noise.
#[derive(Debug, Default)]
pub struct VoiceMeter {
    blocks: u32,
    power: f32,
    floor: Option<f32>,
    /// The lowest floor since the microphone started. The floor itself rises slowly
    /// during long speech.
    lowest_floor: Option<f32>,
    calibration_low: f32,
    level: f32,
}

impl VoiceMeter {
    /// Call when the microphone starts. The noise floor is kept from last time.
    pub fn restart(&mut self) {
        self.blocks = 0;
        self.power = 0.0;
        self.level = 0.0;
        self.calibration_low = 0.0;
        self.lowest_floor = self.floor;
    }

    pub fn update(&mut self, loudness: Loudness) {
        if dbfs(loudness.rms) <= QUIETEST_DBFS {
            return; // a real microphone is never silent, so it is still waking up
        }
        self.power += (loudness.rms * loudness.rms - self.power) * AVERAGING;
        self.blocks += 1;
        if self.blocks <= SETTLING_BLOCKS {
            return;
        }
        let loudness = dbfs(libm::sqrtf(self.power));
        let Some(floor) = &mut self.floor else {
            // The quietest moment, so speaking right away does little harm.
            self.calibration_low = self.calibration_low.min(loudness);
            if self.blocks == SETTLING_BLOCKS + CALIBRATION_BLOCKS {
                self.floor = Some(self.calibration_low);
                self.lowest_floor = self.floor;
            }
            return;
        };
        *floor += if loudness < *floor {
            (loudness - *floor) * FLOOR_FALL
        } else {
            FLOOR_RISE_DB.min(loudness - *floor)
        };
        self.lowest_floor = self.lowest_floor.map(|lowest| lowest.min(*floor));
        let target = ((loudness - *floor - GATE_DB) / RANGE_DB).clamp(0.0, 1.0);
        let speed = if target > self.level { ATTACK } else { RELEASE };
        self.level += (target - self.level) * speed;
    }

    /// The microphone has started completely.
    pub fn is_awake(&self) -> bool {
        self.blocks > SETTLING_BLOCKS
    }

    /// 0.0 for background noise up to 1.0 for a loud voice.
    pub fn level(&self) -> f32 {
        self.level
    }

    /// The loudness of the room without the voice, in dBFS, once calibrated.
    pub fn room(&self) -> Option<f32> {
        self.lowest_floor
    }

    /// In dBFS, once calibrated.
    pub fn noise_floor(&self) -> Option<f32> {
        self.floor
    }
}

#[cfg(test)]
mod tests {
    use super::{HighPass, Loudness, VoiceMeter, dbfs, measure};

    fn at(dbfs: f32) -> Loudness {
        let rms = 10f32.powf(dbfs / 20.0);
        Loudness { rms, peak: rms }
    }

    fn hear(meter: &mut VoiceMeter, blocks: usize, loudness: impl Fn(usize) -> f32) -> Vec<f32> {
        (0..blocks)
            .map(|block| {
                meter.update(at(loudness(block)));
                meter.level()
            })
            .collect()
    }

    fn sine(hertz: f32, amplitude: f32) -> impl Iterator<Item = f32> {
        (0..16_000)
            .map(move |i| (i as f32 / 16_000.0 * hertz * std::f32::consts::TAU).sin() * amplitude)
    }

    #[test]
    fn measures_a_sine_wave_silence_and_no_samples() {
        let loudness = measure(sine(500.0, 0.5));
        assert!((dbfs(loudness.rms) + 9.03).abs() < 0.01);
        assert!((dbfs(loudness.peak) + 6.02).abs() < 0.01);

        assert_eq!(measure([].into_iter()), Loudness::default());
        assert_eq!(dbfs(0.0), -120.0);
    }

    #[test]
    fn high_pass_removes_rumble_and_offset_but_keeps_voices() {
        let filtered = |samples: &mut dyn Iterator<Item = f32>| {
            let mut filter = HighPass::default();
            let all: Vec<f32> = samples.map(|sample| filter.apply(sample)).collect();
            dbfs(measure(all[8_000..].iter().copied()).rms)
        };

        assert!(filtered(&mut sine(50.0, 1.0)) < -23.0);
        assert!(filtered(&mut std::iter::repeat_n(0.5, 16_000)) < -100.0);
        assert!((filtered(&mut sine(1_000.0, 1.0)) + 3.0).abs() < 1.0);
    }

    #[test]
    fn varying_background_noise_does_not_move_the_level() {
        let mut meter = VoiceMeter::default();

        let levels = hear(&mut meter, 600, |block| -66.0 + (block * 7 % 5 * 3) as f32);

        assert!(levels.iter().all(|level| *level == 0.0));
        assert!((-66.0..-54.0).contains(&meter.noise_floor().unwrap()));
    }

    #[test]
    fn a_microphone_that_is_still_waking_up_is_not_background_noise() {
        let mut meter = VoiceMeter::default();
        for _ in 0..50 {
            meter.update(Loudness::default());
        }
        assert!(!meter.is_awake());

        let levels = hear(&mut meter, 60, |_| -60.0);

        assert!(meter.is_awake());
        assert!(levels.iter().all(|level| *level == 0.0));
    }

    #[test]
    fn a_voice_raises_the_level_smoothly_and_silence_lowers_it() {
        let mut meter = VoiceMeter::default();
        hear(&mut meter, 60, |_| -60.0);

        let voice = hear(&mut meter, 60, |_| -30.0);
        let silence = hear(&mut meter, 60, |_| -60.0);

        assert!(voice[59] > 0.5);
        assert!(silence[59] < 0.01);
        let levels = [voice, silence].concat();
        assert!(
            levels
                .windows(2)
                .all(|pair| (pair[0] - pair[1]).abs() < 0.3)
        );
    }

    #[test]
    fn recovers_when_someone_speaks_during_calibration() {
        let mut meter = VoiceMeter::default();
        let speech = |block: usize| if block % 40 < 30 { -30.0 } else { -60.0 };

        let levels = hear(&mut meter, 200, speech);

        assert!(levels[80..].iter().any(|level| *level > 0.4));
    }

    #[test]
    fn long_speech_does_not_count_as_a_loud_room() {
        let mut meter = VoiceMeter::default();
        hear(&mut meter, 60, |_| -60.0);
        meter.restart();
        hear(&mut meter, 900, |_| -40.0);

        assert!(meter.noise_floor().unwrap() > -45.0);
        assert!((-61.0..-59.0).contains(&meter.room().unwrap()));
        meter.restart();
        hear(&mut meter, 60, |_| -60.0);
        assert!((-61.0..-59.0).contains(&meter.room().unwrap()));
    }

    #[test]
    fn restarting_keeps_the_noise_floor_but_not_the_level() {
        let mut meter = VoiceMeter::default();
        hear(&mut meter, 60, |_| -60.0);
        hear(&mut meter, 20, |_| -30.0);
        let floor = meter.noise_floor();

        meter.restart();

        assert_eq!(meter.level(), 0.0);
        assert_eq!(meter.noise_floor(), floor);
    }
}
