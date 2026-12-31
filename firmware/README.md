# Tick firmware

Shows Tick's face on the Waveshare ESP32-S3-Touch-LCD-1.85 and logs
over the built-in USB serial port. Tick looks at your finger while you touch the
screen. Holding a finger still for half a second turns on the microphone, and
Tick moves with your voice. Letting go turns it off, and Tick repeats what you
said, with its mouth following the sound. A short tap stops it. After a minute
without a touch Tick gets sleepy, then sleeps with a darker screen until the next
touch. A double tap shows the portfolio QR code for 20 seconds. There is no AI yet,
and Wi-Fi and battery control are not configured.

- `src/lcd.rs`: ST77916 display driver
- `src/touch.rs`: CST816 touch driver
- `src/mic.rs`: I2S microphone driver
- `src/speaker.rs`: I2S speaker driver
- `src/stack.rs`: stack use measurement
- `src/expander.rs`: LCD and touch reset lines
- `src/panel_init.rs`: Waveshare's register setup for this panel variant
- `src/main.rs`: pins, startup, and frame loop

The face, QR code, states, gestures, and audio measurements come from `../src/`,
shared with the desktop simulator (`gesture.rs`, `audio.rs`, and `voice.rs` are used
only here, but tested there). Those files must stay free of
`std`.

This is a separate Cargo project. The desktop simulator in the repository root
does not need the ESP32 toolchain.

## Build and flash

Requires `espflash` and the `esp` toolchain (`espup install --targets esp32s3`).
From `firmware\` in PowerShell:

```powershell
. "$env:USERPROFILE\export-esp.ps1"
$env:ESPFLASH_PORT = 'COM4'
cargo run --release
```

`cargo run` flashes the board and opens the serial monitor; press Ctrl+C to
exit. It writes the bootloader, partition table, and app, without erasing the
whole flash.

## Audio log

While Tick listens, the serial log shows four lines per second: RMS and peak
(1.0 is full scale), dBFS, the noise floor, and the voice level from 0 to 1. The
first hold after a restart starts with about 0.3 seconds of calibration. After a
recording come its length, loudness, and gain, and after playback the real sample
rate. Audio samples are never logged, saved, or sent. The recording stays in PSRAM
until Tick has said it and is then erased.

## Tuning the sound

| To change | Edit |
|---|---|
| Volume | The small knob beside the USB port, first |
| Playback loudness | `TARGET_PEAK` in `../src/voice.rs`; 1.0 is the loudest without distortion |
| How much quiet voices are raised | `MAX_GAIN_DB` in `../src/voice.rs`; more also raises hiss |
| What counts as silence | `VOICE_ABOVE_NOISE` in `../src/voice.rs` |
| When the mouth opens | `MOUTH_CLOSED_DBFS` and `MOUTH_OPEN_DBFS` in `../src/voice.rs` |
| Reaction while listening | `GATE_DB` and `RANGE_DB` in `../src/audio.rs` |
| Screen brightness | `BRIGHTNESS` and `SLEEP_BRIGHTNESS` in `src/main.rs` |

Two test versions help to find a problem. Flash the normal version again afterwards.

```powershell
cargo run --release --features speaker-test   # every tap plays a quiet 440 Hz tone, no recording
cargo run --release --features raw-audio      # plays recordings without filter and gain
```

## Speaker problems

| Problem | Check |
|---|---|
| No sound at all | The speaker is in the 4-pin connector marked `SPK`, not `UART` or `I2C`. Turn the knob: more than a quarter of its range is silent. Then try `speaker-test` |
| Tone works, voice does not | The log line `Recorded`: a voice should be at least 15 dB above the noise floor |
| Crackling | Turn the knob down. The log shows clipped samples |
| Worried face for two seconds | The microphone or speaker failed. The log says which |

## Restore the factory firmware

The backup is one full 16 MB image, stored outside this repository because it
is a complete copy of the board's flash, including any saved settings:

- File: `H:\Bach\AI charm\tick-factory-backup\factory-16MB.bin`
- Size: 16,777,216 bytes
- SHA-256: `D0060CA97EBBD0823EA268BF027D0ABED66385BFC0BA259C560797FAE03B6917`
- Board: ESP32-S3 revision v0.2 (its MAC address is in `RESTORE.md` beside the image)

This procedure is documented but has not been run yet. It overwrites the whole
flash. Close any serial monitor, check the port (`COM4` below), then run in
PowerShell:

```powershell
$image = 'H:\Bach\AI charm\tick-factory-backup\factory-16MB.bin'
(Get-FileHash $image -Algorithm SHA256).Hash   # must match the value above
uv tool run esptool@5.7.0 --chip esp32s3 --port COM4 --after no-reset write-flash --flash-mode keep --flash-freq keep --flash-size keep 0x0 $image
uv tool run esptool@5.7.0 --chip esp32s3 --port COM4 verify-flash --flash-mode keep --flash-freq keep --flash-size keep 0x0 $image
```

Stop if the hash differs. The last command must report a matching digest; it
then resets the board into the factory firmware. If the port does not connect,
hold BOOT while plugging in USB, release it, and retry.
