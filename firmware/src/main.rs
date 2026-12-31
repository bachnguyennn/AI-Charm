#![no_std]
#![no_main]

// The renderer is shared with the desktop simulator.
#[path = "../../src/animation.rs"]
mod animation;
#[path = "../../src/audio.rs"]
mod audio;
#[path = "../../src/character.rs"]
mod character;
#[allow(dead_code)]
#[path = "../../src/event.rs"]
mod event;
#[path = "../../src/expression.rs"]
mod expression;
#[allow(dead_code)]
#[path = "../../src/eyes.rs"]
mod eyes;
#[path = "../../src/gesture.rs"]
mod gesture;
#[path = "../../src/qr.rs"]
mod qr;
#[allow(dead_code)]
#[path = "../../src/state.rs"]
mod state;

mod expander;
mod lcd;
mod mic;
mod panel_init;
mod stack;
mod touch;

use animation::BlinkAnimator;
use audio::{Loudness, VoiceMeter, dbfs};
use character::draw_character_body;
use esp_backtrace as _;
use esp_hal::{
    clock::CpuClock,
    delay::Delay,
    dma_rx_stream_buffer, dma_tx_buffer,
    gpio::{Level, Output, OutputConfig},
    i2c::master::{Config as I2cConfig, I2c},
    i2s::master::I2s,
    main,
    psram::{Psram, PsramConfig, PsramMode},
    spi::master::Spi,
    time::{Duration, Instant},
};
use event::CharmEvent;
use expression::{BOUNDS, Motion, draw_expression};
use eyes::{LEFT_EYE, RIGHT_EYE};
use gesture::GestureDetector;
use lcd::{Area, FULL_SCREEN, HEIGHT, Lcd, TRANSFER_BYTES, WIDTH};
use log::{error, info, warn};
use mic::Mic;
use qr::{EMPTY_QR_STORAGE, draw_qr_code, encode_portfolio_qr};
use state::{CharmState, handle_event, simulated_event};
use touch::Touch;

// App descriptor required by the ESP-IDF bootloader.
esp_bootloader_esp_idf::esp_app_desc!();

const PIXELS: usize = WIDTH * HEIGHT;
const FRAME_TIME: Duration = Duration::from_micros(16_667); // 60 fps, like the simulator
/// Longer than the simulator's 5 seconds, so there is time to scan the code.
const QR_TIME: core::time::Duration = core::time::Duration::from_secs(20);
const REPORT_INTERVAL: Duration = Duration::from_secs(5);
const AUDIO_REPORT_INTERVAL: Duration = Duration::from_millis(250);
/// After this many failed reads in a row the finger counts as lifted, so a
/// broken touch controller cannot keep the microphone on.
const MAX_TOUCH_FAILURES: u32 = 3;

/// The only part of the face that changes between frames.
const EXPRESSION: Area = Area {
    left: BOUNDS.0,
    top: BOUNDS.1,
    right: BOUNDS.2,
    bottom: BOUNDS.3,
};

#[main]
fn main() -> ! {
    stack::mark();
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_log::init_usb!(peripherals);
    let started = Instant::now();
    let delay = Delay::new();
    info!("Hello from Tick!");

    // The backlight stays off until the first picture is on the panel.
    let mut backlight = Output::new(peripherals.GPIO5, Level::Low, OutputConfig::default());

    let psram = Psram::new(
        peripherals.PSRAM,
        PsramConfig {
            mode: PsramMode::OctalSpi,
            ..Default::default()
        },
    );
    let (memory, memory_size) = psram.raw_parts();
    let frame_bytes = PIXELS * size_of::<u32>();
    assert!(memory_size >= 2 * frame_bytes, "PSRAM is not available");
    // SAFETY: PSRAM is mapped, large enough, aligned, zeroed here, and used
    // only through these two non-overlapping slices.
    let (base, frame) = unsafe {
        memory.write_bytes(0, 2 * frame_bytes);
        core::slice::from_raw_parts_mut(memory.cast::<u32>(), 2 * PIXELS).split_at_mut(PIXELS)
    };
    info!(
        "Memory: {} of {memory_size} PSRAM bytes for 2 frames, {TRANSFER_BYTES} internal bytes for DMA",
        2 * frame_bytes
    );

    let mut i2c = I2c::new(peripherals.I2C0, I2cConfig::default())
        .unwrap()
        .with_sda(peripherals.GPIO11)
        .with_scl(peripherals.GPIO10);
    expander::pulse_reset(&mut i2c, expander::LCD_RESET)
        .expect("LCD reset through the I2C expander failed");

    let mut spi = Spi::new(peripherals.SPI2, lcd::id_read_config())
        .unwrap()
        .with_sck(peripherals.GPIO40)
        .with_cs(peripherals.GPIO21)
        .with_sio0(peripherals.GPIO46)
        .with_sio1(peripherals.GPIO45)
        .with_sio2(peripherals.GPIO42)
        .with_sio3(peripherals.GPIO41);
    let panel_id = lcd::read_panel_id(&mut spi).unwrap();
    info!("LCD panel ID: {panel_id:02x?}");
    if !lcd::is_supported(panel_id) {
        loop {
            error!("Unsupported LCD panel ID {panel_id:02x?}; the screen stays off");
            delay.delay_millis(2000);
        }
    }
    spi.apply_config(&lcd::pixel_config()).unwrap();
    let mut lcd = Lcd::new(
        spi.with_dma(peripherals.DMA_CH0),
        dma_tx_buffer!(TRANSFER_BYTES).unwrap(),
    )
    .unwrap();

    draw_character_body(base, WIDTH, HEIGHT);
    frame.copy_from_slice(base);
    let mut state = CharmState::Idle;
    let mut eyes = [LEFT_EYE, RIGHT_EYE];
    let start = core::time::Duration::ZERO;
    let motion = Motion {
        now: start,
        openness: 1.0,
        voice: 0.0,
    };
    draw_expression(frame, WIDTH, HEIGHT, &state, &eyes, motion);
    lcd.draw(frame, FULL_SCREEN).unwrap();
    backlight.set_high();
    info!("Tick on screen after {} ms", started.elapsed().as_millis());

    let touch_i2c = I2c::new(peripherals.I2C1, I2cConfig::default())
        .unwrap()
        .with_sda(peripherals.GPIO1)
        .with_scl(peripherals.GPIO3);
    let mut touch = match expander::pulse_reset(&mut i2c, expander::TOUCH_RESET)
        .and_then(|()| Touch::new(touch_i2c))
    {
        Ok((touch, id)) => {
            info!("Touch chip ID: {id:#04x}");
            Some(touch)
        }
        Err(error) => {
            error!("Touch is off, the controller did not answer: {error:?}");
            None
        }
    };
    let mut last_touch = None;
    let mut touch_errors = 0u32;
    let mut touch_failures = 0u32;

    let i2s = I2s::new(peripherals.I2S1, peripherals.DMA_CH1, mic::config()).unwrap();
    let mut mic = Mic::new(
        i2s.i2s_rx
            .with_bclk(peripherals.GPIO15)
            .with_ws(peripherals.GPIO2)
            .with_din(peripherals.GPIO39)
            .build(),
        dma_rx_stream_buffer!(mic::BUFFER_BYTES, mic::CHUNK_BYTES),
    );
    let mut voice = VoiceMeter::default();
    let mut loudness = Loudness::default();
    let mut slowest_audio_frame = Duration::ZERO;
    let mut audio_report_start = Instant::now();

    let mut qr_storage = EMPTY_QR_STORAGE;
    let qr_code = encode_portfolio_qr(&mut qr_storage).unwrap();
    let mut gesture = GestureDetector::default();
    let mut state_started_at = start;

    let mut blink = BlinkAnimator::new(0x5449_434B);
    let animation_start = Instant::now();
    let mut report_start = animation_start;
    let (mut frames, mut slowest, mut busy) = (0u32, Duration::ZERO, Duration::ZERO);
    loop {
        let frame_start = Instant::now();
        let now = core::time::Duration::from_micros(animation_start.elapsed().as_micros());

        let position = match touch.as_mut().map(Touch::read) {
            Some(Ok(position)) => {
                touch_failures = 0;
                position
            }
            Some(Err(_)) => {
                touch_errors += 1;
                touch_failures += 1;
                last_touch.filter(|_| touch_failures < MAX_TOUCH_FAILURES)
            }
            None => None,
        };
        match (last_touch, position) {
            (None, Some((x, y))) => info!("Touch down at x={x} y={y}"),
            (Some((x, y)), None) => info!("Touch up, last at x={x} y={y}"),
            _ => {}
        }
        last_touch = position;

        let elapsed = now.saturating_sub(state_started_at);
        let event = gesture.update(now, position).or_else(|| match &state {
            CharmState::ShowingQR if elapsed >= QR_TIME => Some(CharmEvent::Timeout),
            state => simulated_event(state, elapsed),
        });
        let was_showing_qr = state == CharmState::ShowingQR;
        if let Some(event) = event
            && handle_event(&mut state, event)
        {
            info!("{event:?}: now {state:?}");
            state_started_at = now;
        }

        // The microphone runs only while a finger holds Tick.
        let should_listen = state == CharmState::Listening && position.is_some();
        if should_listen && !mic.is_running() {
            mic.start();
            voice.restart();
            loudness = Loudness::default();
            slowest_audio_frame = Duration::ZERO;
            audio_report_start = Instant::now();
            info!("Microphone on");
        } else if !should_listen && mic.is_running() {
            let stats = mic.stop();
            let elapsed = stats.elapsed().as_micros();
            info!(
                "Microphone off after {} ms, {} us into the frame: {} samples, {} Hz, {} dropped buffers, {} slot",
                elapsed / 1000,
                frame_start.elapsed().as_micros(),
                stats.samples,
                stats.samples * 1_000_000 / elapsed.max(1),
                stats.dropped,
                if stats.right_slot { "right" } else { "left" }
            );
            info!(
                "Audio work avg {} us, max {} us per frame; oldest sound shown after {} ms",
                stats.busy.as_micros() / u64::from(stats.polls.max(1)),
                stats.slowest.as_micros(),
                stats.largest_backlog as u64 * 1000 / u64::from(mic::SAMPLE_RATE)
                    + slowest_audio_frame.as_millis()
            );
        }
        mic.poll(|block| {
            if block.rms > loudness.rms {
                loudness = block;
            }
            voice.update(block);
        });
        if mic.is_running() && audio_report_start.elapsed() >= AUDIO_REPORT_INTERVAL {
            audio_report_start = Instant::now();
            info!(
                "Audio: loudest rms {:.5}, peak {:.5}, {:.1} dBFS, noise floor {:.1} dBFS, voice {:.2}",
                loudness.rms,
                loudness.peak,
                dbfs(loudness.rms),
                voice.noise_floor().unwrap_or(f32::NAN),
                voice.level()
            );
            loudness = Loudness::default();
        }

        let is_showing_qr = state == CharmState::ShowingQR;
        if is_showing_qr != was_showing_qr {
            frame.copy_from_slice(base);
            if is_showing_qr {
                draw_qr_code(frame, WIDTH, HEIGHT, &qr_code).unwrap();
            }
            lcd.draw(frame, FULL_SCREEN).unwrap();
        }

        if !is_showing_qr {
            for eye in &mut eyes {
                match position {
                    // Same gaze scale as the simulator's mouse.
                    Some((x, y)) => eye.look_at((x - eye.x) / 4, (y - eye.y) / 4),
                    None => eye.reset_gaze(),
                }
            }
            let motion = Motion {
                now,
                openness: blink.update(now),
                voice: voice.level(),
            };
            for y in EXPRESSION.top..EXPRESSION.bottom {
                let row = y * WIDTH + EXPRESSION.left..y * WIDTH + EXPRESSION.right;
                frame[row.clone()].copy_from_slice(&base[row]);
            }
            draw_expression(frame, WIDTH, HEIGHT, &state, &eyes, motion);
            lcd.draw(frame, EXPRESSION).unwrap();
        }

        let work = frame_start.elapsed();
        frames += 1;
        busy += work;
        slowest = slowest.max(work);
        if mic.is_running() {
            slowest_audio_frame = slowest_audio_frame.max(work);
        }
        let window = report_start.elapsed();
        if window >= REPORT_INTERVAL {
            info!(
                "{} frames in {} ms; frame work avg {} us, max {} us",
                frames,
                window.as_millis(),
                busy.as_micros() / u64::from(frames),
                slowest.as_micros()
            );
            let (stack_used, stack_size) = stack::usage();
            info!("Stack: at most {stack_used} of {stack_size} bytes used");
            if touch_errors > 0 {
                warn!("{touch_errors} touch reads failed");
                touch_errors = 0;
            }
            report_start = Instant::now();
            (frames, slowest, busy) = (0, Duration::ZERO, Duration::ZERO);
        }
        while frame_start.elapsed() < FRAME_TIME {}
    }
}
