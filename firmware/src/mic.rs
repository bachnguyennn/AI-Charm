//! Onboard I2S microphone: 24-bit samples in 32-bit slots at 16 kHz.
//!
//! The pins match Waveshare's schematic and examples. Older boards have an
//! MSM261S4030H0R, newer ones an ICS-43434; both datasheets allow this format
//! and clock. The schematic of the newer boards is not published, so both slots
//! are read and the one with a signal is used.

use crate::audio::{HighPass, Loudness, measure};
use esp_hal::{
    Blocking,
    dma::DmaRxStreamBuf,
    i2s::master::{Channels, DataFormat, I2sRx, I2sRxDmaTransfer, TdmConfig},
    time::{Duration, Instant, Rate},
};
use log::error;

pub const SAMPLE_RATE: u32 = 16_000;
const BLOCK_SAMPLES: usize = 256; // 16 ms
const FULL_SCALE: f32 = 8_388_608.0; // 24 bits
const BYTES_PER_SAMPLE: usize = 8; // one left and one right slot
const BLOCK_BYTES: usize = BLOCK_SAMPLES * BYTES_PER_SAMPLE;
/// Holds 128 ms, much longer than one frame.
pub const BUFFER_BYTES: usize = 8 * BLOCK_BYTES;
/// Small, so that samples arrive every 4 ms.
pub const CHUNK_BYTES: usize = 512;
const STALL_TIME: Duration = Duration::from_millis(100);

#[derive(Clone, Copy)]
pub struct Stats {
    started: Instant,
    last_data: Instant,
    pub samples: u64,
    /// Times the buffer filled up or stopped, so that audio was lost.
    pub dropped: u32,
    pub polls: u32,
    pub busy: Duration,
    pub slowest: Duration,
    /// The most audio that was waiting when it was read, in samples.
    pub largest_backlog: usize,
    pub right_slot: bool,
}

impl Stats {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            started: now,
            last_data: now,
            samples: 0,
            dropped: 0,
            polls: 0,
            busy: Duration::ZERO,
            slowest: Duration::ZERO,
            largest_backlog: 0,
            right_slot: false,
        }
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }
}

type Stopped = (I2sRx<'static, Blocking>, DmaRxStreamBuf);

pub struct Mic {
    // Exactly one of these is `Some` between calls.
    stopped: Option<Stopped>,
    running: Option<I2sRxDmaTransfer<'static, Blocking, DmaRxStreamBuf>>,
    filters: [HighPass; 2],
    stats: Stats,
}

pub fn config() -> TdmConfig {
    TdmConfig::new_tdm_philips()
        .with_sample_rate(Rate::from_hz(SAMPLE_RATE))
        .with_data_format(DataFormat::Data32Channel32)
        .with_channels(Channels::STEREO)
}

impl Mic {
    pub fn new(i2s: I2sRx<'static, Blocking>, buffer: DmaRxStreamBuf) -> Self {
        Self {
            stopped: Some((i2s, buffer)),
            running: None,
            filters: Default::default(),
            stats: Stats::new(),
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.is_some()
    }

    pub fn start(&mut self) {
        self.stats = Stats::new();
        self.filters = Default::default();
        self.start_transfer();
    }

    /// Stops the receiver and the DMA at once and drops audio that was not read.
    pub fn stop(&mut self) -> Stats {
        if let Some(transfer) = &mut self.running {
            self.stats.samples += (transfer.available_bytes() / BYTES_PER_SAMPLE) as u64;
        }
        self.stop_transfer();
        self.stats
    }

    /// Measures the audio that has arrived, without waiting for more.
    pub fn poll(&mut self, mut on_block: impl FnMut(Loudness)) {
        let Some(transfer) = &mut self.running else {
            return;
        };
        let poll_start = Instant::now();
        let mut available = transfer.available_bytes();
        if available > 0 {
            self.stats.last_data = poll_start;
        }
        let backlog = available / BYTES_PER_SAMPLE;
        self.stats.largest_backlog = self.stats.largest_backlog.max(backlog);
        // The DMA stops when the buffer is full.
        let lost = available == BUFFER_BYTES || self.stats.last_data.elapsed() > STALL_TIME;

        let mut block = [0; BLOCK_BYTES];
        while available >= BLOCK_BYTES {
            transfer.pop(&mut block);
            available -= BLOCK_BYTES;
            self.stats.samples += BLOCK_SAMPLES as u64;
            let [left, right] = [0, 1].map(|slot| {
                let filter = &mut self.filters[slot];
                measure(block.chunks_exact(BYTES_PER_SAMPLE).map(|sample| {
                    let bytes = sample[4 * slot..4 * slot + 4].try_into().unwrap();
                    filter.apply((i32::from_le_bytes(bytes) >> 8) as f32 / FULL_SCALE)
                }))
            });
            self.stats.right_slot = right.rms > left.rms;
            on_block(if self.stats.right_slot { right } else { left });
        }
        if lost {
            self.stats.dropped += 1;
            self.stats.last_data = Instant::now();
            self.stop_transfer();
            self.start_transfer();
        }

        let work = poll_start.elapsed();
        self.stats.polls += 1;
        self.stats.busy += work;
        self.stats.slowest = self.stats.slowest.max(work);
    }

    fn start_transfer(&mut self) {
        if let Some((i2s, buffer)) = self.stopped.take() {
            match i2s.read(buffer) {
                Ok(transfer) => self.running = Some(transfer),
                Err((error, i2s, buffer)) => {
                    error!("The microphone did not start: {error:?}");
                    self.stopped = Some((i2s, buffer));
                }
            }
        }
    }

    fn stop_transfer(&mut self) {
        if let Some(transfer) = self.running.take() {
            self.stopped = Some(transfer.stop());
        }
    }
}
