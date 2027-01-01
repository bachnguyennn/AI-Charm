//! Keeps one short recording in memory, prepares it for the speaker, and works out
//! how the mouth moves with it. The firmware moves the samples; nothing is saved.

use crate::audio::{Loudness, dbfs, measure};

pub const SAMPLE_RATE: u32 = 16_000;
/// 15 seconds. As 16-bit samples this is 480,000 bytes.
pub const MAX_SAMPLES: usize = 15 * SAMPLE_RATE as usize;

/// Recordings without anything this much louder than the room, in dB, are not
/// played. On the board the room measured -84 to -60 dBFS, a finger that lifts up to
/// 13 dB more than the room, and a voice at least 20 dB more.
const VOICE_ABOVE_NOISE: f32 = 15.0;
/// The room, when it was too short to measure it.
const USUAL_NOISE_DBFS: f32 = -65.0;
/// Playback brings the loudest moment to this amplitude (-3 dBFS) ...
const TARGET_PEAK: f32 = 0.7;
/// ... but makes nothing more than 20 dB louder, or 30 dB in a room so quiet that
/// its noise then stays below -40 dBFS.
const MAX_GAIN_DB: (f32, f32) = (20.0, 30.0);
const LOUDEST_NOISE_DBFS: f32 = -40.0;

/// Samples erased per frame. The longest recording is gone after half a second.
const WIPE: usize = 8_000;

/// The converter needs a moment to find the clock.
const LEAD: usize = 800; // 50 ms
/// The converter mutes itself after 1024 silent samples. Then its clock can stop
/// without a click.
const TAIL: usize = 1_600; // 100 ms
/// Fades in and out over this many samples, so that a cut makes no click.
const FADE: usize = 320; // 20 ms

/// The mouth follows this much sound at a time.
const WINDOW: usize = 320; // 20 ms
const MOUTH_CLOSED_DBFS: f32 = -40.0;
const MOUTH_OPEN_DBFS: f32 = -16.0;
const ATTACK_TIME: f32 = 0.03;
const RELEASE_TIME: f32 = 0.11;
/// A sound this dark makes a round mouth, and this bright a wide one, in Hz.
const ROUND_HERTZ: f32 = 450.0;
const WIDE_HERTZ: f32 = 1_100.0;

/// Converts an amplitude, where 1.0 is full scale. Louder sounds are clipped.
pub fn to_pcm(sample: f32) -> i16 {
    libm::roundf(sample * 32_768.0) as i16 // `as` clips, and makes NaN 0
}

/// Sound in memory that somebody else owns. It never grows past that memory.
pub struct Recording<'a> {
    memory: &'a mut [i16],
    len: usize,
    /// Everything after this is zero.
    used: usize,
    loudest: Loudness,
    /// Samples at the limit of 16 bits.
    clipped: u32,
}

impl<'a> Recording<'a> {
    pub fn new(memory: &'a mut [i16]) -> Self {
        Self {
            memory,
            len: 0,
            used: 0,
            loudest: Loudness::default(),
            clipped: 0,
        }
    }

    /// Starts again. `wipe` removes the old sound.
    pub fn clear(&mut self) {
        self.len = 0;
        self.loudest = Loudness::default();
        self.clipped = 0;
    }

    /// Erases a part of an old sound. Call once per frame, because erasing all of a
    /// long recording at once would delay the picture.
    pub fn wipe(&mut self) {
        let start = self.used.saturating_sub(WIPE).max(self.len);
        self.memory[start..self.used.max(start)].fill(0);
        self.used = start;
    }

    /// Adds what still fits.
    pub fn push(&mut self, samples: &[f32]) {
        let count = samples.len().min(self.memory.len() - self.len);
        let samples = &samples[..count];
        for (slot, sample) in self.memory[self.len..].iter_mut().zip(samples) {
            *slot = to_pcm(*sample);
            self.clipped += u32::from(matches!(*slot, i16::MIN | i16::MAX));
        }
        self.len += count;
        self.used = self.used.max(self.len);
        let loudness = measure(samples.iter().copied());
        self.loudest.rms = self.loudest.rms.max(loudness.rms);
        self.loudest.peak = self.loudest.peak.max(loudness.peak);
    }

    /// Adds a piece of a reply, as much as still fits.
    pub fn push_reply(&mut self, samples: &[i16]) {
        let count = samples.len().min(self.memory.len() - self.len);
        self.memory[self.len..][..count].copy_from_slice(&samples[..count]);
        self.len += count;
        self.used = self.used.max(self.len);
        let peak = samples.iter().map(|sample| sample.unsigned_abs()).max();
        let peak = f32::from(peak.unwrap_or(0)) / 32_768.0;
        self.loudest.peak = self.loudest.peak.max(peak);
    }

    pub fn is_full(&self) -> bool {
        self.len == self.memory.len()
    }

    /// Nothing was recorded, or nobody spoke. `noise` is the loudness of the room in
    /// dBFS, if known.
    pub fn is_silent(&self, noise: Option<f32>) -> bool {
        dbfs(self.loudest.rms) < noise.unwrap_or(USUAL_NOISE_DBFS) + VOICE_ABOVE_NOISE
    }

    pub fn samples(&self) -> &[i16] {
        &self.memory[..self.len]
    }

    /// The loudest block and the loudest sample.
    pub fn loudest(&self) -> Loudness {
        self.loudest
    }

    pub fn clipped(&self) -> u32 {
        self.clipped
    }

    /// A reply is played as it is, but never louder than the speaker was tested with.
    pub fn reply_gain(&self) -> f32 {
        (TARGET_PEAK / self.loudest.peak.max(f32::MIN_POSITIVE)).min(1.0)
    }

    /// How much louder to play this so that every voice is easy to hear.
    pub fn gain(&self, noise: Option<f32>) -> f32 {
        let most = (LOUDEST_NOISE_DBFS - noise.unwrap_or(USUAL_NOISE_DBFS))
            .clamp(MAX_GAIN_DB.0, MAX_GAIN_DB.1);
        let most = libm::expf(most / 20.0 * core::f32::consts::LN_10);
        (TARGET_PEAK / self.loudest.peak.max(f32::MIN_POSITIVE)).min(most)
    }
}

/// Plays samples once: a moment of silence, the sound with soft ends, and silence
/// until the speaker can be switched off.
pub struct Playback {
    len: usize,
    gain: f32,
    next: usize,
    /// More sound can come. Until then there is silence.
    is_open: bool,
    /// Silent samples in the pauses so far, and how many of them before the last pause.
    paused: usize,
    paused_before: usize,
    /// Where the last pause began, counted with the silence of the earlier ones.
    pause_at: usize,
    voice: f32,
    round: f32,
}

impl Playback {
    /// Plays `len` samples.
    pub fn new(len: usize, gain: f32) -> Self {
        Self {
            len,
            gain,
            next: 0,
            is_open: false,
            paused: 0,
            paused_before: 0,
            pause_at: 0,
            voice: 0.0,
            round: 0.0,
        }
    }

    /// Plays the first `len` samples while the rest still arrives.
    pub fn open(len: usize, gain: f32) -> Self {
        Self {
            is_open: true,
            ..Self::new(len, gain)
        }
    }

    /// Another sentence is there, so now `len` samples can be played.
    pub fn extend(&mut self, len: usize, gain: f32) {
        if self.is_open {
            (self.len, self.gain) = (len, gain);
        }
    }

    /// Nothing more will come.
    pub fn close(&mut self) {
        self.is_open = false;
    }

    /// Writes the next part of the sound. After the end it writes silence.
    pub fn fill(&mut self, samples: &[i16], block: &mut [i16]) {
        for slot in block {
            *slot = match self.next.checked_sub(LEAD) {
                Some(time) if time - self.paused < self.len => {
                    let at = time - self.paused;
                    let end = if self.is_open { FADE } else { self.len - at };
                    let fade = (at + 1).min(end).min(FADE) as f32 / FADE as f32;
                    to_pcm(f32::from(samples[at]) / 32_768.0 * self.gain * fade)
                }
                Some(time) if self.is_open => {
                    if time != self.pause_at + self.paused - self.paused_before {
                        (self.pause_at, self.paused_before) = (time, self.paused);
                    }
                    self.paused += 1;
                    0
                }
                _ => 0,
            };
            self.next += 1;
        }
    }

    /// Fades out from the next sample on.
    pub fn cancel(&mut self) {
        let at = self.next.saturating_sub(LEAD + self.paused);
        self.len = self.len.min(at + FADE);
        self.is_open = false;
    }

    /// Everything that will be played so far, with all the silence.
    pub fn total(&self) -> usize {
        LEAD + self.paused + self.len + TAIL
    }

    /// Silent samples between the sentences, because the next one was late.
    pub fn paused(&self) -> usize {
        self.paused
    }

    /// Whether everything was heard after `played` samples have left the speaker.
    pub fn is_over(&self, played: usize) -> bool {
        !self.is_open && played >= self.total()
    }

    /// How many samples of the sound were heard.
    fn heard(&self, played: usize) -> usize {
        let time = played.saturating_sub(LEAD);
        let at = if time <= self.pause_at {
            time.saturating_sub(self.paused_before)
        } else {
            let before = self.pause_at - self.paused_before;
            time.saturating_sub(self.paused).max(before)
        };
        at.min(self.len)
    }

    /// Follows the sound that is heard right now. Returns how far the mouth opens
    /// and how round it is, from 0.0 to 1.0. `played` is the number of samples that
    /// have left the speaker, and `seconds` the time since the last call.
    pub fn mouth(&mut self, samples: &[i16], played: usize, seconds: f32) -> (f32, f32) {
        let end = self.heard(played);
        let start = self.heard(played.saturating_sub(WINDOW));
        let heard = samples[start..end]
            .iter()
            .map(|sample| f32::from(*sample) / 32_768.0 * self.gain);
        let silence = core::iter::repeat_n(0.0, WINDOW - (end - start));
        let level = dbfs(measure(heard.clone().chain(silence)).rms);
        let open = (level - MOUTH_CLOSED_DBFS) / (MOUTH_OPEN_DBFS - MOUTH_CLOSED_DBFS);
        let open = open.clamp(0.0, 1.0);
        let time = if open > self.voice {
            ATTACK_TIME
        } else {
            RELEASE_TIME
        };
        self.voice = ease(self.voice, open, seconds, time);
        if open > 0.0 {
            let round = (WIDE_HERTZ - brightness(heard)) / (WIDE_HERTZ - ROUND_HERTZ);
            self.round = ease(self.round, round.clamp(0.0, 1.0), seconds, RELEASE_TIME);
        }
        // Without this a pause would never close the mouth completely.
        (if self.voice < 0.02 { 0.0 } else { self.voice }, self.round)
    }
}

/// Moves toward `to`. The result hardly depends on the frame rate.
fn ease(from: f32, to: f32, seconds: f32, time: f32) -> f32 {
    from + (to - from) * (1.0 - libm::expf(-seconds / time))
}

/// The average frequency of a sound in Hz: how fast it changes compared with how
/// loud it is.
fn brightness(samples: impl Iterator<Item = f32>) -> f32 {
    let (mut last, mut changes, mut squares) = (None, 0.0f32, 0.0f32);
    for sample in samples {
        let change = sample - last.unwrap_or(sample);
        changes += change * change;
        squares += sample * sample;
        last = Some(sample);
    }
    let ratio = changes / squares.max(f32::MIN_POSITIVE);
    libm::sqrtf(ratio) * SAMPLE_RATE as f32 / core::f32::consts::TAU
}

/// A quiet 440 Hz tone of 250 ms, to check the speaker.
pub fn test_tone() -> impl Iterator<Item = f32> {
    const AMPLITUDE: f32 = 0.063; // -24 dBFS
    (0..SAMPLE_RATE / 4).map(|at| {
        let turn = (at * 440 % SAMPLE_RATE) as f32 / SAMPLE_RATE as f32;
        AMPLITUDE * libm::sinf(turn * core::f32::consts::TAU)
    })
}

/// Four notes that go up, for the end of the timer.
pub fn chime() -> impl Iterator<Item = f32> {
    const NOTES: [u32; 4] = [523, 659, 784, 1047];
    const LENGTH: u32 = SAMPLE_RATE / 5;
    const AMPLITUDE: f32 = 0.2;
    NOTES.into_iter().flat_map(|hertz| {
        (0..LENGTH).map(move |at| {
            let turn = (at * hertz % SAMPLE_RATE) as f32 / SAMPLE_RATE as f32 * 2.0 - 1.0;
            // Almost a sine, but much faster.
            let wave = 4.0 * turn * (1.0 - turn.abs());
            // Without a click at both ends.
            let fade = (at as f32 / 80.0).min(1.0) * (1.0 - at as f32 / LENGTH as f32);
            AMPLITUDE * wave * fade
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chime_is_short_quiet_and_without_clicks() {
        let sound: Vec<f32> = chime().collect();
        assert_eq!(sound.len(), 12_800);
        let loudest = sound.iter().fold(0.0, |most: f32, at| most.max(at.abs()));
        assert!((0.15..=0.2).contains(&loudest));
        let jump = sound.windows(2).map(|pair| (pair[1] - pair[0]).abs());
        assert!(jump.fold(0.0, f32::max) < 0.2);
    }

    const FRAME: f32 = 1.0 / 60.0;

    fn sine(hertz: f32, amplitude: f32, count: usize) -> Vec<f32> {
        (0..count)
            .map(|at| (at as f32 / 16_000.0 * hertz * std::f32::consts::TAU).sin() * amplitude)
            .collect()
    }

    fn pcm(samples: &[f32]) -> Vec<i16> {
        samples.iter().map(|sample| to_pcm(*sample)).collect()
    }

    /// The mouth once per frame while `samples` play.
    fn mouths(samples: &[i16], gain: f32) -> Vec<(f32, f32)> {
        let mut playback = Playback::new(samples.len(), gain);
        (0..)
            .map(|frame| frame * 16_000 / 60)
            .take_while(|played| *played < LEAD + samples.len() + TAIL)
            .map(|played| playback.mouth(samples, played, FRAME))
            .collect()
    }

    #[test]
    fn converts_to_16_bits_and_clips_what_is_too_loud() {
        assert_eq!(to_pcm(0.0), 0);
        assert_eq!(to_pcm(0.5), 16_384);
        assert_eq!(to_pcm(-1.0), i16::MIN);
        assert_eq!(to_pcm(1.0), i16::MAX);
        assert_eq!(to_pcm(-9.0), i16::MIN);
        assert_eq!(to_pcm(f32::NAN), 0);
    }

    #[test]
    fn a_recording_stops_at_the_end_of_its_memory() {
        let mut memory = [0; 100];
        let mut recording = Recording::new(&mut memory);

        recording.push(&[0.25; 60]);
        assert!(!recording.is_full());
        recording.push(&[0.25; 60]);
        recording.push(&[0.25; 60]);

        assert!(recording.is_full());
        assert_eq!(recording.samples(), [8_192; 100]);
        assert_eq!(MAX_SAMPLES * size_of::<i16>(), 480_000);
    }

    #[test]
    fn clearing_removes_the_old_sound_from_memory() {
        let mut memory = [0; 100];
        let mut recording = Recording::new(&mut memory);
        recording.push(&[1.0; 50]);
        assert_eq!(recording.clipped(), 50);

        recording.clear();
        assert!(recording.samples().is_empty() && recording.is_silent(None));
        recording.push(&[0.5; 10]); // before the old sound is erased
        recording.wipe();
        assert_eq!(recording.samples(), [16_384; 10]);
        recording.clear();
        recording.wipe();

        assert_eq!(
            (recording.clipped(), recording.loudest()),
            (0, Loudness::default())
        );
        assert_eq!(memory, [0; 100]);
    }

    #[test]
    fn a_voice_is_recognized_in_a_quiet_and_in_a_noisy_room() {
        // Levels in dBFS as measured on the board.
        for (noise, loudest, expected) in [
            (Some(-84.0), -80.7, true),
            (Some(-84.0), -71.3, true), // a finger that lifts
            (Some(-84.0), -60.0, false),
            (Some(-61.0), -54.0, true),
            (Some(-61.0), -41.0, false),
            (None, -55.0, true),
            (None, -41.0, false),
        ] {
            let mut memory = [0; 1_600];
            let mut recording = Recording::new(&mut memory);
            assert!(recording.is_silent(noise));
            let amplitude = 10f32.powf(loudest / 20.0) * std::f32::consts::SQRT_2;
            recording.push(&sine(500.0, amplitude, 1_600));
            assert_eq!(recording.is_silent(noise), expected, "{noise:?} {loudest}");
        }
    }

    #[test]
    fn quiet_voices_get_louder_within_limits_and_nothing_clips() {
        for (amplitude, noise, expected) in [
            (0.02, None, 0.356), // 25 dB
            (0.02, Some(-60.0), 0.2),
            (0.02, Some(-84.0), 0.632), // 30 dB
            (0.2, Some(-84.0), 0.7),
            (1.0, None, 0.7),
        ] {
            let mut memory = [0; 4_000];
            let mut recording = Recording::new(&mut memory);
            recording.push(&sine(500.0, amplitude, 4_000));

            let mut played = vec![0; 6_000];
            Playback::new(4_000, recording.gain(noise)).fill(recording.samples(), &mut played);

            let peak = played.iter().map(|sample| sample.unsigned_abs()).max();
            let peak = f32::from(peak.unwrap()) / 32_768.0;
            assert!((peak - expected).abs() < 0.01, "{amplitude}: {peak}");
        }
        let mut memory = [];
        assert!(Recording::new(&mut memory).gain(Some(-120.0)) < 32.0);
    }

    #[test]
    fn playback_keeps_the_speed_fades_both_ends_and_becomes_silent() {
        let samples = [16_384; 4_000];
        let mut playback = Playback::new(4_000, 1.0);
        let mut played = vec![1; 8_000];
        for block in played.chunks_mut(128) {
            playback.fill(&samples, block);
        }

        let (start, end) = (LEAD, LEAD + samples.len());
        assert!(played[..start].iter().all(|sample| *sample == 0));
        assert!(played[end..].iter().all(|sample| *sample == 0));
        assert_eq!(played[start + FADE..end - FADE], samples[2 * FADE..]);
        let steps = played.windows(2).map(|pair| pair[0].abs_diff(pair[1]));
        assert!(steps.max().unwrap() <= 52);
        assert!(playback.total() > end + 1_024);
    }

    #[test]
    fn a_cancelled_playback_fades_out_at_once() {
        let samples = [16_384; 4_000];
        for before in [0, 900, 2_000, 4_700, 6_000] {
            let mut playback = Playback::new(4_000, 1.0);
            let mut played = vec![0; before + 4_000];
            playback.fill(&samples, &mut played[..before]);
            playback.cancel();
            playback.cancel(); // once per frame is fine
            playback.fill(&samples, &mut played[before..]);

            let steps = played.windows(2).map(|pair| pair[0].abs_diff(pair[1]));
            assert!(steps.max().unwrap() <= 52, "{before}");
            assert!(
                played[(before + FADE).max(LEAD + FADE)..]
                    .iter()
                    .all(|sample| *sample == 0)
            );
        }
    }

    #[test]
    fn an_empty_or_tiny_recording_plays_without_trouble() {
        for samples in [&[][..], &[20_000][..]] {
            let mut block = [1; 2_000];
            Playback::new(samples.len(), 1.0).fill(samples, &mut block);
            assert!(block.iter().all(|sample| sample.abs() < 100));
            assert!(mouths(samples, 1.0).iter().all(|(open, _)| *open < 0.3));
        }
    }

    #[test]
    fn the_mouth_opens_with_the_sound_and_closes_in_pauses() {
        let word = sine(700.0, 0.5, 8_000);
        let sound = pcm(&[word.clone(), vec![0.0; 8_000], word].concat());

        let mouths = mouths(&sound, 1.0);

        let open = |second: f32| mouths[((second + 0.05) * 60.0) as usize].0;
        assert_eq!(open(-0.04), 0.0);
        assert!(open(0.1) > 0.9, "opens within 100 ms");
        assert!(open(0.45) > 0.99);
        assert!((0.2..0.8).contains(&open(0.6)), "closes gently");
        assert_eq!(open(0.98), 0.0);
        assert!(open(1.2) > 0.9);
        assert!(
            mouths
                .windows(2)
                .all(|pair| (pair[0].0 - pair[1].0).abs() < 0.45)
        );
    }

    #[test]
    fn louder_sounds_open_the_mouth_farther_and_noise_does_not() {
        let open = |amplitude| mouths(&pcm(&sine(700.0, amplitude, 8_000)), 1.0)[30].0;
        assert_eq!(open(0.01), 0.0);
        assert!(open(0.03) > 0.0 && open(0.03) < open(0.1) && open(0.1) < open(0.3));
    }

    #[test]
    fn dark_sounds_make_a_round_mouth_and_bright_ones_a_wide_mouth() {
        let round = |hertz| mouths(&pcm(&sine(hertz, 0.5, 8_000)), 1.0)[30].1;
        assert!(round(350.0) > 0.9);
        assert!((0.2..0.8).contains(&round(800.0)));
        assert!(round(2_500.0) < 0.1);
    }

    #[test]
    fn the_mouth_moves_the_same_at_30_and_60_frames_per_second() {
        let sound = pcm(&sine(700.0, 0.5, 8_000));
        let open = |rate: usize| {
            let mut playback = Playback::new(sound.len(), 1.0);
            (0..rate * 7 / 10)
                .map(|frame| {
                    playback
                        .mouth(&sound, frame * 16_000 / rate, 1.0 / rate as f32)
                        .0
                })
                .last()
                .unwrap()
        };
        assert!((open(30) - open(60)).abs() < 0.12);
    }

    #[test]
    fn the_test_tone_is_quiet_and_has_the_right_pitch_and_length() {
        let tone: Vec<f32> = test_tone().collect();
        assert_eq!(tone.len(), 4_000);
        assert!(measure(tone.iter().copied()).peak < 0.064);
        let rises = tone
            .windows(2)
            .filter(|pair| pair[0] < 0.0 && pair[1] >= 0.0);
        assert!((109..=110).contains(&rises.count()));
    }

    #[test]
    fn a_reply_takes_the_place_of_the_recording() {
        let mut memory = [0; 100];
        let mut recording = Recording::new(&mut memory);
        recording.push(&[0.5; 80]);
        recording.clear();
        recording.push_reply(&[7; 20]);
        recording.wipe(); // erases the question, and nothing else
        recording.push_reply(&[8; 10]);
        assert_eq!(recording.samples(), [[7; 10], [7; 10], [8; 10]].concat());
        assert_eq!(recording.reply_gain(), 1.0);
        recording.push_reply(&[9; 1_000]);
        assert_eq!(recording.samples().len(), 100);
        // The loudest possible reply is played at the level the speaker can take.
        recording.push_reply(&[i16::MIN]);
        assert!((recording.reply_gain() - TARGET_PEAK).abs() < 0.001);
        recording.clear();
        recording.wipe();
        assert_eq!(memory, [0; 100]);
    }

    /// Plays one sentence, and another that arrives `late` samples after the first
    /// was over. Returns what left the speaker and the mouth for every block.
    fn play_late(late: usize) -> (Vec<i16>, Vec<f32>, Playback) {
        let sound = pcm(&sine(700.0, 0.5, 8_000));
        let mut playback = Playback::open(4_000, 1.0);
        let (mut played, mut mouths) = (Vec::new(), Vec::new());
        while played.len() < LEAD + 8_000 + late + TAIL {
            if played.len() >= LEAD + 4_000 + late {
                playback.extend(8_000, 1.0);
                playback.close();
                playback.extend(1, 1.0); // too late
            }
            assert!(!playback.is_over(played.len()));
            let mut block = [1; 100];
            playback.fill(&sound, &mut block);
            played.extend(block);
            mouths.push(playback.mouth(&sound, played.len(), 100.0 / 16_000.0).0);
        }
        (played, mouths, playback)
    }

    #[test]
    fn a_late_sentence_makes_a_silent_pause_and_nothing_is_lost() {
        let (straight, ..) = play_late(0);
        for late in [100, 3_000, 40_000] {
            let (played, mouths, playback) = play_late(late);
            let pause = LEAD + 4_000;
            assert_eq!(played[..pause], straight[..pause]);
            assert!(
                played[pause..pause + late]
                    .iter()
                    .all(|sample| *sample == 0)
            );
            assert_eq!(played[pause + late..], straight[pause..]);
            assert!(playback.is_over(played.len()) && playback.total() == played.len());
            assert_eq!(playback.paused(), late);
            if late > 10_000 {
                assert!(mouths[(pause - 200) / 100] > 0.9);
                assert_eq!(mouths[(pause + late - 200) / 100], 0.0);
                assert!(mouths[(pause + late + 2_000) / 100] > 0.9);
            }
        }
    }

    #[test]
    fn the_mouth_follows_what_is_heard_and_not_what_is_in_the_buffer() {
        let sound = [1_000; 8_000];
        let mut playback = Playback::open(4_000, 1.0);
        playback.fill(&sound, &mut vec![0; LEAD + 5_000]);
        let heard = |playback: &Playback, time| playback.heard(LEAD + time);
        assert_eq!(heard(&playback, 3_000), 3_000);
        assert_eq!(heard(&playback, 4_500), 4_000);
        playback.extend(8_000, 1.0);
        playback.fill(&sound, &mut [0; 1_500]);
        assert_eq!(heard(&playback, 3_990), 3_990);
        assert_eq!(heard(&playback, 4_990), 4_000);
        assert_eq!(heard(&playback, 5_500), 4_500);
    }

    #[test]
    fn a_tap_ends_a_reply_that_is_still_arriving() {
        let sound = [16_384; 8_000];
        for before in [LEAD + 1_000, LEAD + 4_500] {
            let mut playback = Playback::open(4_000, 1.0);
            playback.fill(&sound, &mut vec![0; before]);
            playback.cancel();
            playback.extend(8_000, 1.0);
            let mut rest = vec![1; 4_000];
            playback.fill(&sound, &mut rest);
            assert!(rest[FADE..].iter().all(|sample| *sample == 0));
            assert!(playback.is_over(before + FADE + TAIL));
        }
    }
}
