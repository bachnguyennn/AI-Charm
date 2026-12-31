#![no_std]
#![no_main]

// The renderer is shared with the desktop simulator.
#[path = "../../src/animation.rs"]
mod animation;
#[path = "../../src/character.rs"]
mod character;
#[allow(dead_code)]
#[path = "../../src/eyes.rs"]
mod eyes;
#[path = "../../src/geometry.rs"]
mod geometry;

mod lcd;
mod panel_init;
mod test_pattern;

use animation::BlinkAnimator;
use character::draw_character_base;
use esp_backtrace as _;
use esp_hal::{
    clock::CpuClock,
    delay::Delay,
    dma_tx_buffer,
    gpio::{Level, Output, OutputConfig},
    i2c::master::{Config as I2cConfig, I2c},
    main,
    psram::{Psram, PsramConfig, PsramMode},
    spi::master::Spi,
    time::{Duration, Instant},
};
use eyes::{LEFT_EYE, RIGHT_EYE, draw_eye};
use lcd::{Area, FULL_SCREEN, HEIGHT, Lcd, TRANSFER_BYTES, WIDTH};
use log::{error, info};

// App descriptor required by the ESP-IDF bootloader.
esp_bootloader_esp_idf::esp_app_desc!();

const PIXELS: usize = WIDTH * HEIGHT;
const FRAME_TIME: Duration = Duration::from_micros(16_667); // 60 fps, like the simulator
const REPORT_INTERVAL: Duration = Duration::from_secs(5);

/// The only part of the face that changes between frames.
const EYES: Area = Area {
    left: (LEFT_EYE.x - LEFT_EYE.width / 2) as usize,
    top: (LEFT_EYE.y - LEFT_EYE.height / 2) as usize,
    right: (RIGHT_EYE.x + RIGHT_EYE.width / 2 + 1) as usize,
    bottom: (RIGHT_EYE.y + RIGHT_EYE.height / 2 + 1) as usize,
};

#[main]
fn main() -> ! {
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_log::init_usb!(peripherals);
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
    lcd::reset_panel(&mut i2c).expect("LCD reset through the I2C expander failed");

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

    for (name, color) in test_pattern::COLORS {
        frame.fill(color);
        lcd.draw(frame, FULL_SCREEN).unwrap();
        backlight.set_high();
        info!("LCD test: sent solid {name}");
        delay.delay_millis(2000);
    }
    test_pattern::draw_geometry(frame);
    lcd.draw(frame, FULL_SCREEN).unwrap();
    info!("LCD test: sent geometry pattern");
    delay.delay_millis(10_000);

    let started = Instant::now();
    draw_character_base(base, WIDTH, HEIGHT);
    info!("Tick base drawn in {} us", started.elapsed().as_micros());
    frame.copy_from_slice(base);
    let started = Instant::now();
    lcd.draw(frame, FULL_SCREEN).unwrap();
    info!("Full screen sent in {} us", started.elapsed().as_micros());

    let mut blink = BlinkAnimator::new(0x5449_434B);
    let animation_start = Instant::now();
    let mut report_start = animation_start;
    let (mut frames, mut slowest, mut busy) = (0u32, Duration::ZERO, Duration::ZERO);
    loop {
        let frame_start = Instant::now();
        let now = core::time::Duration::from_micros(animation_start.elapsed().as_micros());
        let openness = blink.update(now);
        for y in EYES.top..EYES.bottom {
            let row = y * WIDTH + EYES.left..y * WIDTH + EYES.right;
            frame[row.clone()].copy_from_slice(&base[row]);
        }
        for eye in [&LEFT_EYE, &RIGHT_EYE] {
            draw_eye(frame, WIDTH, HEIGHT, eye, openness);
        }
        lcd.draw(frame, EYES).unwrap();

        let work = frame_start.elapsed();
        frames += 1;
        busy += work;
        slowest = slowest.max(work);
        let window = report_start.elapsed();
        if window >= REPORT_INTERVAL {
            info!(
                "{} frames in {} ms; frame work avg {} us, max {} us",
                frames,
                window.as_millis(),
                busy.as_micros() / u64::from(frames),
                slowest.as_micros()
            );
            report_start = Instant::now();
            (frames, slowest, busy) = (0, Duration::ZERO, Duration::ZERO);
        }
        while frame_start.elapsed() < FRAME_TIME {}
    }
}
