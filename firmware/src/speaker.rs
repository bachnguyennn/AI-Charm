//! Speaker output: a PCM5101 converter followed by an APA2068 amplifier.
//!
//! The pins match Waveshare's schematic and both of its examples. At 16 kHz the
//! converter needs exactly 64 clocks per sample, so each 16-bit sample is sent in a
//! 32-bit slot, to both sides. Neither chip has a pin that software can switch: the
//! amplifier is always on, its volume is the small knob on the board, and the
//! converter mutes itself in silence.

use crate::voice::SAMPLE_RATE;
use esp_hal::{
    Blocking,
    dma::DmaTxStreamBuf,
    i2s::master::{Channels, DataFormat, I2sTx, I2sTxDmaTransfer, TdmConfig},
    time::{Duration, Instant, Rate},
};
use log::error;

const BLOCK_SAMPLES: usize = 128; // 8 ms
/// One block, so that every push completes a part of the buffer.
pub const CHUNK_BYTES: usize = BLOCK_SAMPLES * 2;
/// Holds 96 ms: longer than one frame and the 50 ms that a log line can wait for a
/// computer, and short enough that a tap stops Tick quickly.
pub const BUFFER_BYTES: usize = 12 * CHUNK_BYTES;
const STALL_TIME: Duration = Duration::from_millis(100);

#[derive(Clone, Copy)]
pub struct Stats {
    started: Instant,
    last_progress: Instant,
    pushed: usize,
    /// Samples that have left the speaker.
    pub played: usize,
    /// The buffer ran empty or the DMA stood still, so the speaker was stopped.
    pub failed: bool,
    pub polls: u32,
    pub busy: Duration,
    pub slowest: Duration,
}

impl Stats {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            started: now,
            last_progress: now,
            pushed: 0,
            played: 0,
            failed: false,
            polls: 0,
            busy: Duration::ZERO,
            slowest: Duration::ZERO,
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
}

type Stopped = (I2sTx<'static, Blocking>, DmaTxStreamBuf);

pub struct Speaker {
    // Exactly one of these is `Some` between calls.
    stopped: Option<Stopped>,
    running: Option<I2sTxDmaTransfer<'static, Blocking, DmaTxStreamBuf>>,
    stats: Stats,
}

pub fn config() -> TdmConfig {
    TdmConfig::new_tdm_philips()
        .with_sample_rate(Rate::from_hz(SAMPLE_RATE))
        .with_data_format(DataFormat::Data32Channel16)
        .with_channels(Channels::MONO)
}

impl Speaker {
    pub fn new(i2s: I2sTx<'static, Blocking>, buffer: DmaTxStreamBuf) -> Self {
        Self {
            stopped: Some((i2s, buffer)),
            running: None,
            stats: Stats::new(),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    /// Starts with a full buffer from `fill`, which writes the next samples each time.
    /// Returns false when the speaker does not start.
    pub fn start(&mut self, mut fill: impl FnMut(&mut [i16])) -> bool {
        self.stop();
        self.stats = Stats::new();
        if let Some((i2s, mut buffer)) = self.stopped.take() {
            for _ in 0..BUFFER_BYTES / CHUNK_BYTES {
                buffer.push(&next_block(&mut fill));
                self.stats.pushed += BLOCK_SAMPLES;
            }
            match i2s.write(buffer) {
                Ok(transfer) => self.running = Some(transfer),
                Err((error, i2s, buffer)) => {
                    error!("The speaker did not start: {error:?}");
                    self.stopped = Some((i2s, erase(buffer)));
                }
            }
        }
        self.is_running()
    }

    /// Stops the clock and the DMA at once, and erases the sound in the buffer.
    pub fn stop(&mut self) {
        if let Some(transfer) = self.running.take() {
            let (i2s, buffer) = transfer.stop();
            self.stopped = Some((i2s, erase(buffer)));
        }
    }

    /// Fills the space that has been played, without waiting. A gap in the sound
    /// stops the speaker, because starting again in the middle would click.
    pub fn poll(&mut self, mut fill: impl FnMut(&mut [i16])) -> Stats {
        let Some(transfer) = &mut self.running else {
            return self.stats;
        };
        let poll_start = Instant::now();
        let mut available = transfer.available_bytes();
        if available > 0 {
            self.stats.last_progress = poll_start;
        }
        self.stats.played = self.stats.pushed - (BUFFER_BYTES - available) / 2;
        // The DMA stops when the buffer is empty, and it can miss a block that
        // arrives at that very moment.
        if available == BUFFER_BYTES || self.stats.last_progress.elapsed() > STALL_TIME {
            self.stats.failed = true;
            self.stop();
        } else {
            while available >= CHUNK_BYTES {
                transfer.push(&next_block(&mut fill));
                available -= CHUNK_BYTES;
                self.stats.pushed += BLOCK_SAMPLES;
            }
        }
        let work = poll_start.elapsed();
        self.stats.polls += 1;
        self.stats.busy += work;
        self.stats.slowest = self.stats.slowest.max(work);
        self.stats
    }
}

/// Also forgets how far the buffer was filled.
fn erase(buffer: DmaTxStreamBuf) -> DmaTxStreamBuf {
    let (descriptors, mut memory) = buffer.split();
    memory.fill(0);
    DmaTxStreamBuf::new(descriptors, memory).unwrap() // it was valid before
}

fn next_block(fill: &mut impl FnMut(&mut [i16])) -> [u8; CHUNK_BYTES] {
    let mut samples = [0; BLOCK_SAMPLES];
    fill(&mut samples);
    let mut bytes = [0; CHUNK_BYTES];
    for (bytes, sample) in bytes.chunks_exact_mut(2).zip(samples) {
        bytes.copy_from_slice(&sample.to_le_bytes());
    }
    bytes
}
