#![no_std]
#![no_main]

extern crate alloc;

// The renderer is shared with the desktop simulator.
#[path = "../../src/audio.rs"]
mod audio;
#[path = "../../src/clock.rs"]
mod clock;
#[allow(dead_code)]
#[path = "../../src/event.rs"]
mod event;
#[allow(dead_code)]
#[path = "../../src/face.rs"]
mod face;
#[path = "../../src/gesture.rs"]
mod gesture;
#[path = "../../src/lettering.rs"]
mod lettering;
#[path = "../../src/motion.rs"]
mod motion;
#[path = "../../src/painter.rs"]
mod painter;
#[path = "../../src/protocol.rs"]
mod protocol;
#[path = "../../src/qr.rs"]
mod qr;
#[path = "../../src/raster.rs"]
mod raster;
#[path = "../../src/setup.rs"]
mod setup;
#[allow(dead_code)]
#[path = "../../src/state.rs"]
mod state;
#[path = "../../src/voice.rs"]
mod voice;

mod backend;
mod expander;
mod lcd;
mod mic;
mod net;
mod panel_init;
mod portal;
mod speaker;
mod stack;
mod store;
mod touch;

use audio::{Loudness, VoiceMeter, dbfs};
use backend::BACKEND;
use esp_backtrace as _;
use esp_hal::{
    Blocking,
    clock::CpuClock,
    delay::Delay,
    dma_rx_stream_buffer, dma_tx_buffer, dma_tx_stream_buffer,
    gpio::DriveMode,
    i2c::{
        self,
        master::{Config as I2cConfig, I2c, SoftwareTimeout},
    },
    i2s::master::I2s,
    ledc::{
        LSGlobalClkSource, Ledc, LowSpeed,
        channel::{self, ChannelIFace},
        timer::{self, TimerIFace},
    },
    main,
    psram::{Psram, PsramConfig, PsramMode},
    ram,
    spi::master::Spi,
    time::{Duration, Instant, Rate},
};
use event::CharmEvent;
use face::Expression;
use gesture::{CodeCloser, GestureDetector};
use heapless::Vec;
use lcd::{Area, FULL_SCREEN, HEIGHT, Lcd, TRANSFER_BYTES, WIDTH};
use log::{error, info, warn};
use mic::Mic;
use motion::{Animator, Input};
use net::{Answer, Command, News, Screen};
use painter::{Painter, outgoing};
use protocol::{Action, PIECE, TurnError};
use qr::{EMPTY_QR_STORAGE, draw_qr_code, encode_portfolio_qr, encode_qr};
use raster::{Canvas, Rect};
use speaker::Speaker;
use state::{CharmState, expression, handle_event};
use tinyrlibc as _;
use touch::Touch;
use voice::{MAX_SAMPLES, Playback, Recording, SAMPLE_RATE, chime, test_tone};

// App descriptor required by the ESP-IDF bootloader.
esp_bootloader_esp_idf::esp_app_desc!();

/// Time since the start of the animation.
type Time = core::time::Duration;

const PIXELS: usize = WIDTH * HEIGHT;
const FRAME_TIME: Duration = Duration::from_micros(16_667); // 60 fps, like the simulator
/// Backlight in percent, awake and asleep. A lower number uses less power.
const BRIGHTNESS: u8 = 100;
const SLEEP_BRIGHTNESS: u8 = 20;
/// Longer than the simulator's 5 seconds, so there is time to scan the code.
const QR_TIME: Time = Time::from_secs(20);
/// Stops listening even if the microphone sends nothing. A recording is full after 15.
const LISTEN_TIME: Time = Time::from_secs(16);
/// Tick thinks for at least this long before it answers.
const THINK_TIME: Time = Time::from_millis(600);
const ERROR_TIME: Time = Time::from_secs(3);
/// Somebody who waited longer should know that it did not work.
const RETRY_TIME: Time = Time::from_secs(5);
/// Longer than the network takes to give up, also for a second try and for a server that
/// must wake up.
const ANSWER_TIME: Time = Time::from_secs(145);
const SETUP_TIME: Time = Time::from_secs(6 * 60);
/// After a code is closed, no double tap counts for this time.
const REOPEN_TIME: Time = Time::from_secs(1);
/// Holding the portfolio code this long opens setup.
const SETUP_HOLD_TIME: Time = Time::from_secs(2);
/// Holding the setup screen this long removes all saved Wi-Fi networks.
const FORGET_TIME: Time = Time::from_secs(5);
/// For the encryption, in the slow but large memory.
const NETWORK_BYTES: usize = 512 * 1024;
/// A tap plays a tone and nothing is recorded.
const SPEAKER_TEST: bool = cfg!(feature = "speaker-test");
/// Recordings are played back exactly as they came in.
const RAW: bool = cfg!(feature = "raw-audio");
const REPORT_INTERVAL: Duration = Duration::from_secs(5);
const AUDIO_REPORT_INTERVAL: Duration = Duration::from_millis(250);
/// After this many failed reads in a row the finger counts as lifted, so a
/// broken touch controller cannot keep the microphone on.
const MAX_TOUCH_FAILURES: u32 = 3;
/// After this many the touch controller is reset, about every 10 seconds. The
/// picture stops for 0.13 seconds.
const TOUCH_RESET_FAILURES: u32 = 600;

fn send(lcd: &mut Lcd, frame: &[u32], areas: &[Rect]) {
    for area in outgoing(areas) {
        let area = Area {
            left: area.left as usize,
            top: area.top as usize,
            right: area.right as usize,
            bottom: area.bottom as usize,
        };
        lcd.draw(frame, area).unwrap();
    }
}

fn reset_touch(i2c: &mut I2c<'_, Blocking>, touch: &mut Touch) -> Result<u8, i2c::master::Error> {
    expander::pulse_reset(i2c, expander::TOUCH_RESET)?;
    touch.wake()
}

/// Moves to the next state, if `event` means something in this one.
fn change(state: &mut CharmState, since: &mut Time, event: CharmEvent, now: Time) -> bool {
    let is_changed = handle_event(state, event);
    if is_changed {
        info!("{event:?}: now {state:?}");
        *since = now;
    }
    is_changed
}

/// What happens after Tick has said everything.
fn finished(action: Action) -> CharmEvent {
    match action {
        Action::ShowQr => CharmEvent::QrRequested,
        Action::None | Action::Sleep => CharmEvent::AudioFinished,
    }
}

#[main]
fn main() -> ! {
    stack::mark();
    let peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_log::init_usb!(peripherals);
    let started = Instant::now();
    let delay = Delay::new();
    info!("Hello from Tick!");

    // The backlight stays off until the first picture is on the panel.
    let mut ledc = Ledc::new(peripherals.LEDC);
    ledc.set_global_slow_clock(LSGlobalClkSource::APBClk);
    let mut backlight_timer = ledc.timer::<LowSpeed>(timer::Number::Timer0);
    backlight_timer
        .configure(timer::config::Config {
            duty: timer::config::Duty::Duty11Bit,
            clock_source: timer::LSClockSource::APBClk,
            frequency: Rate::from_khz(24), // too high to hear
        })
        .unwrap();
    let mut backlight = ledc.channel(channel::Number::Channel0, peripherals.GPIO5);
    backlight
        .configure(channel::config::Config {
            timer: &backlight_timer,
            duty_pct: 0,
            drive_mode: DriveMode::PushPull,
        })
        .unwrap();

    let psram = Psram::new(
        peripherals.PSRAM,
        PsramConfig {
            mode: PsramMode::OctalSpi,
            ..Default::default()
        },
    );
    let (memory, memory_size) = psram.raw_parts();
    let frame_bytes = PIXELS * size_of::<u32>();
    let voice_bytes = MAX_SAMPLES * size_of::<i16>();
    assert!(
        memory_size >= frame_bytes + voice_bytes + NETWORK_BYTES,
        "PSRAM is not available"
    );
    // SAFETY: PSRAM is mapped, large enough, aligned, zeroed here, and used
    // only through these two slices and the heap, which do not overlap.
    let (frame, voice_memory) = unsafe {
        memory.write_bytes(0, frame_bytes + voice_bytes);
        (
            core::slice::from_raw_parts_mut(memory.cast::<u32>(), PIXELS),
            core::slice::from_raw_parts_mut(memory.add(frame_bytes).cast::<i16>(), MAX_SAMPLES),
        )
    };
    if BACKEND.is_some() {
        // The radio needs fast memory, so that comes first.
        esp_alloc::heap_allocator!(#[ram(reclaimed)] size: esp_bootloader_esp_idf::RECLAIMED_MEMORY_SIZE);
        esp_alloc::heap_allocator!(size: 64 * 1024);
        // SAFETY: see above.
        unsafe {
            esp_alloc::HEAP.add_region(esp_alloc::HeapRegion::new(
                memory.add(frame_bytes + voice_bytes),
                NETWORK_BYTES,
                esp_alloc::MemoryCapability::External.into(),
            ));
        }
    }
    let internal_bytes = TRANSFER_BYTES + mic::BUFFER_BYTES + speaker::BUFFER_BYTES;
    info!(
        "Memory: {frame_bytes} bytes for the frame and {voice_bytes} for a recording, of {memory_size} PSRAM bytes; {internal_bytes} internal bytes for DMA"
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

    let mut state = CharmState::Idle;
    let start = Time::ZERO;
    let mut animator = Animator::new(0x5449_434B);
    let mut painter = Painter::new(&mut Canvas::new(frame, WIDTH, HEIGHT));
    let face = animator.update(start, expression(&state, start, start), Input::default());
    painter.draw(&mut Canvas::new(frame, WIDTH, HEIGHT), &face);
    lcd.draw(frame, FULL_SCREEN).unwrap();
    let mut brightness = BRIGHTNESS;
    backlight.set_duty(brightness).unwrap();
    info!("Tick on screen after {} ms", started.elapsed().as_millis());

    let touch_i2c = I2cConfig::default()
        .with_software_timeout(SoftwareTimeout::Transaction(Duration::from_millis(5)));
    let mut touch = Touch::new(
        I2c::new(peripherals.I2C1, touch_i2c)
            .unwrap()
            .with_sda(peripherals.GPIO1)
            .with_scl(peripherals.GPIO3),
    );
    match reset_touch(&mut i2c, &mut touch) {
        Ok(id) => info!("Touch chip ID: {id:#04x}"),
        Err(error) => error!("The touch controller did not answer: {error:?}"),
    }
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
    let i2s = I2s::new(peripherals.I2S0, peripherals.DMA_CH2, speaker::config()).unwrap();
    let mut speaker = Speaker::new(
        i2s.i2s_tx
            .with_bclk(peripherals.GPIO48)
            .with_ws(peripherals.GPIO38)
            .with_dout(peripherals.GPIO47)
            .build(),
        dma_tx_stream_buffer!(speaker::BUFFER_BYTES, speaker::CHUNK_BYTES),
    );
    let mut recording = Recording::new(voice_memory);
    // Samples of the recording that the network has, and if it also knows the end.
    let (mut sent, mut is_sent) = (0, false);
    // The backend cannot know the whole question yet, and this is the first try.
    let mut may_retry = false;
    let mut turn = 0u32;
    // Somebody still wants to hear this turn.
    let mut is_waiting = false;
    // Why a reply that is still heard has no end.
    let mut broken_by: Option<TurnError> = None;
    // Until then the sound of a reply must begin.
    let mut reply_ends = embassy_time::Instant::MIN;
    let mut action = Action::None;
    // The face right after Tick has spoken.
    let mut mood = Expression::Happy;
    let mut setup = 0u32;
    if let Some(backend) = &BACKEND {
        net::start(
            backend,
            peripherals.TIMG0,
            peripherals.CPU_CTRL,
            peripherals.WIFI,
            peripherals.FLASH,
        );
    }
    let mut playback = Playback::new(0, 1.0);
    let mut released_at = Instant::now();
    let mut voice = VoiceMeter::default();
    let mut loudness = Loudness::default();
    let mut slowest_audio_frame = Duration::ZERO;
    let mut audio_report_start = Instant::now();

    let mut qr_storage = EMPTY_QR_STORAGE;
    let qr_code = encode_portfolio_qr(&mut qr_storage).unwrap();
    let mut gesture = GestureDetector::default();
    let mut code_closer = CodeCloser::default();
    let mut code_seen_at = Time::ZERO;
    let mut state_started_at = start;
    let mut touched_at = start;
    let mut is_asleep = false;
    let mut was_sent_to_sleep = false;
    let mut pages = clock::Pages::new();
    let mut is_celebrating = false;
    // What to show below a large "NO" while the worried face is there.
    let mut missing = None;

    let animation_start = Instant::now();
    let mut report_start = animation_start;
    let (mut frames, mut slowest, mut busy) = (0u32, Duration::ZERO, Duration::ZERO);
    let mut last_frame = start;
    loop {
        let frame_start = Instant::now();
        let now = Time::from_micros(animation_start.elapsed().as_micros());
        let frame_seconds = (now - last_frame).as_secs_f32();
        last_frame = now;

        let mut is_touch_certain = false;
        let position = match touch.read() {
            Ok(position) => {
                is_touch_certain = true;
                touch_failures = 0;
                position
            }
            Err(_) => {
                touch_errors += 1;
                touch_failures = touch_failures.wrapping_add(1);
                if touch_failures.is_multiple_of(TOUCH_RESET_FAILURES) && !speaker.is_running() {
                    let result = reset_touch(&mut i2c, &mut touch);
                    warn!("Touch controller reset: {result:?}");
                }
                last_touch.filter(|_| touch_failures < MAX_TOUCH_FAILURES)
            }
        };
        match (last_touch, position) {
            (None, Some((x, y))) => info!("Touch down at x={x} y={y}"),
            (Some((x, y)), None) => info!("Touch up, last at x={x} y={y}"),
            _ => {}
        }
        last_touch = position;
        if position.is_some() {
            touched_at = now;
            // What the last reply asked for ends with the next touch.
            was_sent_to_sleep = false;
            mood = Expression::Happy;
        }

        let elapsed = now.saturating_sub(state_started_at);
        let is_wake_touch = is_asleep && position.is_some();
        gesture.waits = state == CharmState::Idle && pages.is_timer();
        let mut touch_event = gesture.update(now, position);
        if state == CharmState::Idle {
            touch_event = touch_event.filter(|event| !pages.handle(*event, now));
        }
        let is_code = matches!(state, CharmState::ShowingQR | CharmState::SettingUp);
        let is_closed = code_closer.update(is_code.then_some(elapsed), position.is_some());
        if is_code {
            code_seen_at = now;
            // Without a backend there is nothing to set up.
            let opens_setup = BACKEND.is_some()
                && state == CharmState::ShowingQR
                && gesture.held(now) >= SETUP_HOLD_TIME;
            touch_event = if is_closed {
                Some(CharmEvent::Tap)
            } else {
                opens_setup.then_some(CharmEvent::ButtonPressed)
            };
        } else if now.saturating_sub(code_seen_at) < REOPEN_TIME {
            // More quick taps to close a code must not open it again.
            touch_event = touch_event.filter(|event| *event != CharmEvent::DoubleTap);
        }
        if is_wake_touch {
            gesture.spend_touch();
        }
        if touch_failures == MAX_TOUCH_FAILURES && state == CharmState::Listening {
            // Nobody knows whether the finger is still there, so nothing is sent. The
            // release that the detector sees now does not count in this state.
            warn!("The touch sensor does not answer, so the recording is thrown away");
            recording.clear();
            let event = CharmEvent::AudioFailed;
            change(&mut state, &mut state_started_at, event, now);
        }
        let event = touch_event.or_else(|| match &state {
            CharmState::ShowingQR if elapsed >= QR_TIME => Some(CharmEvent::Timeout),
            CharmState::Error | CharmState::Offline if elapsed >= ERROR_TIME => {
                Some(CharmEvent::Timeout)
            }
            CharmState::SettingUp if elapsed >= SETUP_TIME => Some(CharmEvent::Timeout),
            CharmState::Thinking if elapsed >= ANSWER_TIME => Some(CharmEvent::AudioFailed),
            CharmState::Listening if recording.is_full() || elapsed >= LISTEN_TIME => {
                Some(CharmEvent::Timeout)
            }
            _ => None,
        });
        let was_showing_qr = state == CharmState::ShowingQR;
        let was_setting_up = state == CharmState::SettingUp;
        if SPEAKER_TEST && event == Some(CharmEvent::Tap) && !speaker.is_running() {
            recording.clear();
            for sample in test_tone() {
                recording.push(&[sample]);
            }
            playback = Playback::new(recording.samples().len(), 1.0);
            released_at = Instant::now();
            if speaker.start(|block| playback.fill(recording.samples(), block)) {
                state = CharmState::Speaking;
                state_started_at = now;
            }
        } else if let Some(event) = event
            && !(SPEAKER_TEST && event == CharmEvent::ButtonPressed)
            && change(&mut state, &mut state_started_at, event, now)
            && event == CharmEvent::Tap
        {
            // A second quick tap must not open the QR code.
            gesture = GestureDetector::default();
        }

        if state == CharmState::Idle
            && !speaker.is_running()
            && !mic.is_running()
            // A cancelled turn must end first, and a finger may be about to speak.
            && !is_waiting
            && position.is_none()
            && pages.is_over(now)
        {
            info!("The study time is over");
            (touched_at, state_started_at) = (now, now);
            (was_sent_to_sleep, mood) = (false, Expression::Excited);
            (action, broken_by) = (Action::None, None);
            recording.clear();
            for sample in chime() {
                recording.push(&[sample]);
            }
            playback = Playback::new(recording.samples().len(), 1.0);
            released_at = Instant::now();
            // Without the speaker the face still tells it.
            if speaker.start(|block| playback.fill(recording.samples(), block)) {
                (state, is_celebrating) = (CharmState::Speaking, true);
            }
        }

        // First take what the microphone heard while it was held.
        let was_listening = mic.is_running();
        mic.poll(|samples, block| {
            if block.rms > loudness.rms {
                loudness = block;
            }
            voice.update(block);
            if voice.is_awake() {
                recording.push(samples);
            }
        });

        if was_listening && !mic.is_running() {
            let event = CharmEvent::AudioFailed;
            change(&mut state, &mut state_started_at, event, now);
        }

        // The microphone runs only while a finger holds Tick. A failed touch read
        // can never start it, and stops it after `MAX_TOUCH_FAILURES`.
        let should_listen = state == CharmState::Listening
            && position.is_some()
            && (is_touch_certain || mic.is_running())
            && !speaker.is_running();
        if should_listen && !mic.is_running() {
            recording.clear();
            (is_sent, may_retry) = (false, true);
            mic.start();
            voice.restart();
            loudness = Loudness::default();
            slowest_audio_frame = Duration::ZERO;
            audio_report_start = Instant::now();
            if mic.is_running() {
                info!("Microphone on");
                net::WANTED.signal(embassy_time::Instant::now());
            } else {
                let event = CharmEvent::AudioFailed;
                change(&mut state, &mut state_started_at, event, now);
            }
        } else if !should_listen && mic.is_running() {
            let stats = mic.stop();
            released_at = Instant::now();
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
                stats.largest_backlog as u64 * 1000 / u64::from(SAMPLE_RATE)
                    + slowest_audio_frame.as_millis()
            );
        }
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

        let is_talking = matches!(
            state,
            CharmState::Listening | CharmState::Thinking | CharmState::Speaking
        );
        if is_waiting && !is_talking {
            is_waiting = false;
            net::cancel(turn);
        }
        if !is_talking {
            net::WANTED.reset();
        }
        if !is_talking || (state == CharmState::Listening && !mic.is_running()) {
            // Otherwise a hold without a microphone would wait for an old answer.
            (is_sent, may_retry) = (false, true);
        }
        while let Ok(Answer { turn: of, news }) = net::ANSWERS.try_receive() {
            // Otherwise nobody waits for it any more.
            let is_wanted = is_waiting && of == turn;
            let event = match news {
                _ if !is_wanted => None,
                News::Asked => {
                    may_retry = false;
                    None
                }
                News::End(result) => {
                    is_waiting = false;
                    net::HEARD.clear();
                    playback.close();
                    match result {
                        Ok(())
                            if state == CharmState::Thinking
                                && embassy_time::Instant::now() >= reply_ends =>
                        {
                            missing = Some(TurnError::TimedOut.missing());
                            Some(CharmEvent::AudioFailed)
                        }
                        Ok(()) if state == CharmState::Thinking => Some(finished(action)),
                        Ok(()) => None,
                        // The whole recording is still here for one more try, after the
                        // finger lets go.
                        Err(_)
                            if may_retry
                                && (state == CharmState::Listening
                                    || now.saturating_sub(state_started_at) < RETRY_TIME) =>
                        {
                            (may_retry, is_sent) = (false, false);
                            None
                        }
                        Err(error) if state == CharmState::Speaking => {
                            broken_by = Some(error);
                            None
                        }
                        Err(error) => {
                            missing = Some(error.missing());
                            Some(match error {
                                TurnError::Offline | TurnError::Connection => CharmEvent::Offline,
                                _ => CharmEvent::AudioFailed,
                            })
                        }
                    }
                }
                News::Reply(reply, arrived) => {
                    // Its sound takes the place of the question.
                    recording.clear();
                    playback = Playback::open();
                    if reply.is_mock {
                        info!("This is a test reply, not a real answer");
                    }
                    action = reply.action;
                    mood = match reply.mood {
                        Expression::Idle => Expression::Happy,
                        mood => mood,
                    };
                    let time = embassy_time::Duration::from_secs(reply.expires_in.as_secs());
                    reply_ends = arrived + time;
                    None
                }
                News::Sound(samples, ends_sentence) => {
                    recording.push_reply(&samples);
                    let (len, gain) = (recording.samples().len(), recording.reply_gain());
                    playback.extend(len, gain, ends_sentence);
                    if speaker.is_running() || !playback.has_sound() {
                        None
                    } else if embassy_time::Instant::now() >= reply_ends {
                        missing = Some(TurnError::TimedOut.missing());
                        Some(CharmEvent::AudioFailed)
                    } else if speaker.start(|block| playback.fill(recording.samples(), block)) {
                        Some(CharmEvent::ResponseReceived)
                    } else {
                        Some(CharmEvent::AudioFailed)
                    }
                }
            };
            if let Some(event) = event {
                let is_changed = change(&mut state, &mut state_started_at, event, now);
                was_sent_to_sleep =
                    is_changed && event == CharmEvent::AudioFinished && action == Action::Sleep;
                if state != CharmState::Speaking && is_waiting {
                    is_waiting = false;
                    net::cancel(turn);
                }
            }
        }
        if BACKEND.is_some() && !is_sent {
            let has_ended = state == CharmState::Thinking;
            let is_silent = recording.is_silent(voice.room());
            if has_ended && is_silent {
                info!("Nobody spoke");
                // A smile would look as if Tick had understood something.
                mood = Expression::Confused;
                let event = CharmEvent::AudioFinished;
                change(&mut state, &mut state_started_at, event, now);
            } else if (has_ended && !is_waiting) || (mic.is_running() && !was_listening) {
                // Already when somebody begins to speak, because connecting takes time.
                // Again after that, if the first try failed meanwhile.
                turn = turn.wrapping_add(1);
                (action, broken_by) = (Action::None, None);
                (is_waiting, sent) = (true, 0);
                net::QUESTIONS.signal(turn);
            }
            // Silence does not leave Tick, and before the room is measured nobody knows
            // what silence is.
            let is_heard = has_ended || (mic.is_running() && voice.room().is_some());
            if is_waiting && !is_silent && is_heard {
                let samples = recording.samples();
                while has_ended || samples.len() - sent >= PIECE {
                    let piece = &samples[sent..samples.len().min(sent + PIECE)];
                    // Without any sound it is the end.
                    let heard = (!piece.is_empty()).then(|| Vec::from_slice(piece).unwrap());
                    if net::HEARD.try_send((turn, heard)).is_err() {
                        break; // no room, so go on with the next picture
                    }
                    sent += piece.len();
                    if piece.is_empty() {
                        is_sent = true;
                        break;
                    }
                }
            }
        }
        if BACKEND.is_none()
            && state == CharmState::Thinking
            && now.saturating_sub(state_started_at) >= THINK_TIME
        {
            let loudest = recording.loudest();
            let noise = voice.room();
            let gain = if RAW { 1.0 } else { recording.gain(noise) };
            info!(
                "Recorded {} ms: loudest rms {:.1} dBFS, peak {:.1} dBFS, {} clipped samples, gain {:.1} dB",
                recording.samples().len() * 1000 / SAMPLE_RATE as usize,
                dbfs(loudest.rms),
                dbfs(loudest.peak),
                recording.clipped(),
                dbfs(gain)
            );
            playback = Playback::new(recording.samples().len(), gain);
            let event = if recording.is_silent(noise) {
                CharmEvent::AudioFinished
            } else if speaker.start(|block| playback.fill(recording.samples(), block)) {
                CharmEvent::ResponseReceived
            } else {
                CharmEvent::AudioFailed
            };
            change(&mut state, &mut state_started_at, event, now);
        }
        let (mut spoken, mut round) = (0.0, 0.0);
        if speaker.is_running() {
            if !matches!(state, CharmState::Thinking | CharmState::Speaking) {
                playback.cancel();
            }
            let stats = speaker.poll(|block| playback.fill(recording.samples(), block));
            (spoken, round) = playback.mouth(recording.samples(), stats.played, frame_seconds);
            let expected = playback.total() as u64 * 1000 / u64::from(SAMPLE_RATE);
            let is_done = playback.is_over(stats.played);
            let has_failed =
                !is_done && (stats.failed || stats.elapsed().as_millis() > expected + 1000);
            if is_done || has_failed {
                speaker.stop();
                let time = stats.elapsed().as_micros();
                info!(
                    "Played {} samples in {} ms, {} Hz; speaker work avg {} us, max {} us per frame; speaker on {} ms after the finger; {} ms of waiting between sentences",
                    stats.played,
                    time / 1000,
                    stats.played as u64 * 1_000_000 / time.max(1),
                    stats.busy.as_micros() / u64::from(stats.polls.max(1)),
                    stats.slowest.as_micros(),
                    (released_at.elapsed().as_micros().saturating_sub(time)) / 1000,
                    playback.paused() * 1000 / SAMPLE_RATE as usize
                );
                missing = broken_by.map(TurnError::missing);
                let event = if has_failed {
                    error!("The sound had a gap or took too long");
                    CharmEvent::AudioFailed
                } else if broken_by.is_some() {
                    // This must not look finished.
                    CharmEvent::AudioFailed
                } else {
                    finished(action)
                };
                let is_changed = change(&mut state, &mut state_started_at, event, now);
                was_sent_to_sleep =
                    is_changed && event == CharmEvent::AudioFinished && action == Action::Sleep;
                action = Action::None;
            }
        }
        // Nothing is kept once it is not needed any more.
        if !speaker.is_running() && !matches!(state, CharmState::Listening | CharmState::Thinking) {
            recording.clear();
        }
        recording.wipe();

        if state != CharmState::Idle {
            pages.show_face();
        }
        if matches!(state, CharmState::Offline | CharmState::Error) {
            mood = Expression::Idle;
        } else {
            missing = None;
        }
        let is_setting_up = state == CharmState::SettingUp;
        if is_setting_up && !was_setting_up {
            // The touch that opened setup must not count as a long hold in it.
            gesture.spend_touch();
            setup = setup.wrapping_add(1);
            let _ = net::COMMANDS.try_send(Command::OpenSetup(setup));
            let areas = painter.erase(&mut Canvas::new(frame, WIDTH, HEIGHT));
            animator.restart();
            send(&mut lcd, frame, &areas);
        }
        if was_setting_up && !is_setting_up {
            let _ = net::COMMANDS.try_send(Command::CloseSetup);
        }
        let is_showing_qr = state == CharmState::ShowingQR;
        if is_setting_up {
            if gesture.held(now) >= FORGET_TIME {
                // The answer ends setup.
                let _ = net::COMMANDS.try_send(Command::ForgetNetworks);
                gesture.spend_touch();
            }
            let screen = net::SCREENS.try_take();
            match screen.filter(|(number, _)| *number == setup) {
                Some((_, Screen::Code(text))) => {
                    let areas = painter.erase(&mut Canvas::new(frame, WIDTH, HEIGHT));
                    let mut storage = EMPTY_QR_STORAGE;
                    let code = encode_qr(&text, &mut storage).unwrap();
                    let code = draw_qr_code(frame, WIDTH, HEIGHT, &code).unwrap();
                    painter.covered(code);
                    send(&mut lcd, frame, &areas);
                    send(&mut lcd, frame, &[code]);
                }
                Some((_, Screen::Done)) => {
                    let event = CharmEvent::Timeout;
                    change(&mut state, &mut state_started_at, event, now);
                }
                Some((_, Screen::Failed)) => {
                    let event = CharmEvent::SetupFailed;
                    change(&mut state, &mut state_started_at, event, now);
                }
                None => {}
            }
        } else if is_showing_qr {
            if !was_showing_qr {
                // A finger that was already down must not go on to open setup.
                gesture.spend_touch();
                brightness = BRIGHTNESS;
                backlight.set_duty(brightness).unwrap();
                let areas = painter.erase(&mut Canvas::new(frame, WIDTH, HEIGHT));
                let code = draw_qr_code(frame, WIDTH, HEIGHT, &qr_code).unwrap();
                painter.covered(code);
                animator.restart();
                let mut all = [code; 11];
                all[..areas.len()].copy_from_slice(&areas);
                send(&mut lcd, frame, &all);
            }
        } else {
            let mut input = Input {
                voice: if state == CharmState::Speaking {
                    spoken
                } else {
                    voice.level()
                },
                round,
                microphone: mic.is_running(),
                look: position.map(|(x, y)| (x as f32 / 180.0 - 1.0, y as f32 / 180.0 - 1.0)),
            };
            let elapsed = now.saturating_sub(state_started_at);
            let mut expression = if was_sent_to_sleep && state == CharmState::Idle {
                Expression::Sleeping
            } else {
                match expression(&state, elapsed, now.saturating_sub(touched_at)) {
                    Expression::Happy => mood,
                    expression => expression,
                }
            };
            is_asleep = expression == Expression::Sleeping;
            if BACKEND.is_some() {
                painter.mark = net::mark();
            }
            let next = if is_asleep {
                (brightness - 1).max(SLEEP_BRIGHTNESS)
            } else {
                (brightness + 8).min(BRIGHTNESS)
            };
            if next != brightness {
                brightness = next;
                backlight.set_duty(brightness).unwrap();
            }
            is_celebrating &= state == CharmState::Speaking;
            if is_celebrating {
                expression = Expression::Excited;
            }
            if pages.is_studying() {
                // Also in the dark, where the first touch only brings the light back.
                expression = Expression::Idle;
                input.look = input.look.or(Some((0.0, 1.0)));
            }
            let face = animator.update(now, expression, input);
            let canvas = &mut Canvas::new(frame, WIDTH, HEIGHT);
            let problem = missing.map(|label| lettering::Screen {
                time: *b" NO  ",
                label,
                bar: None,
            });
            let areas = match problem.or_else(|| pages.screen(now, backend::now())) {
                Some(screen) => painter.draw_page(canvas, &face, &screen),
                None => painter.draw(canvas, &face),
            };
            send(&mut lcd, frame, &areas);
        }

        let work = frame_start.elapsed();
        frames += 1;
        busy += work;
        slowest = slowest.max(work);
        if mic.is_running() {
            slowest_audio_frame = slowest_audio_frame.max(work);
        }
        let window = report_start.elapsed();
        // A log line can wait for the computer, which could make a gap in the sound.
        if window >= REPORT_INTERVAL && !speaker.is_running() {
            info!(
                "{} frames in {} ms; frame work avg {} us, max {} us",
                frames,
                window.as_millis(),
                busy.as_micros() / u64::from(frames),
                slowest.as_micros()
            );
            let (stack_used, stack_size) = stack::usage();
            info!("Stack: at most {stack_used} of {stack_size} bytes used");
            if BACKEND.is_some() {
                info!(
                    "Network stack: at most {} of {} bytes used",
                    stack::second_used(),
                    net::STACK_BYTES
                );
                let internal = esp_alloc::MemoryCapability::Internal.into();
                info!(
                    "Heap: {} fast and {} slow bytes free",
                    esp_alloc::HEAP.free_caps(internal),
                    esp_alloc::HEAP.free() - esp_alloc::HEAP.free_caps(internal)
                );
            }
            if touch_errors > 0 {
                warn!("{touch_errors} touch reads failed");
                touch_errors = 0;
            }
            report_start = Instant::now();
            (frames, slowest, busy) = (0, Duration::ZERO, Duration::ZERO);
        }
        // Breathing in the dark needs only half the pictures.
        let is_dark = brightness == SLEEP_BRIGHTNESS;
        let frame_time = FRAME_TIME * if is_dark { 2 } else { 1 };
        while frame_start.elapsed() < frame_time {}
    }
}
