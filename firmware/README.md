# Tick firmware

Shows Tick's face on the Waveshare ESP32-S3-Touch-LCD-1.85 and logs
over the built-in USB serial port. Tick looks at your finger while you touch the
screen. Holding a finger still for half a second turns on the microphone, and
Tick moves with your voice. Letting go turns it off and sends the recording to the
backend, and Tick plays the reply with its mouth following the sound. A tap stops it. After a minute
without a touch Tick gets sleepy, then sleeps with a darker screen until the next
touch. A double tap shows the portfolio QR code for 20 seconds. Battery control is not
configured.

A swipe to the side changes the page: the face, a clock, and a timer for 25 minutes of
studying. On the timer, a tap starts and pauses, and a double tap sets it back. It goes on
behind the other pages and while you talk. At the end Tick plays four notes and celebrates.
The clock needs a network once after every start and only knows Eastern time.

- `src/lcd.rs`: ST77916 display driver
- `src/touch.rs`: CST816 touch driver
- `src/mic.rs`: I2S microphone driver
- `src/speaker.rs`: I2S speaker driver
- `src/net.rs`: Wi-Fi and voice turns, on the second core
- `src/backend.rs`: HTTPS client
- `src/portal.rs`: Tick's own network and the setup page
- `src/store.rs`: saved networks
- `src/stack.rs`: stack use measurement
- `src/expander.rs`: LCD and touch reset lines
- `src/panel_init.rs`: Waveshare's register setup for this panel variant
- `src/main.rs`: pins, startup, and frame loop

The face, QR code, states, gestures, and audio measurements come from `../src/`,
shared with the desktop simulator (`gesture.rs`, `audio.rs`, `voice.rs`, `protocol.rs`, and
`setup.rs` are used only here, but tested there). Those files must stay free of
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

## Wi-Fi and the backend

The build reads `../backend/.local/`, which `dev_setup.py` makes (see
[../backend/README.md](../backend/README.md)). It holds the backend's name and port, the
certificate authority, and the device credential, and is never in Git. The finished program
contains the credential, so do not share it. Without that folder the build
stops. With `--features echo` it is not needed: the radio stays off and Tick repeats what it
hears.

1. On the computer, from `../backend`, start the test server and leave it running. Allow it
   in the Windows firewall for private networks only. It prints the computer's addresses:

   ```powershell
   uv run --no-project --with-requirements requirements.txt python serve_local.py
   ```
2. On Tick, double tap, then hold the code for two seconds, until a new one appears.
3. Scan it with the phone's camera and join `BMO-setup`. If the phone says that there is no
   internet, stay connected.
4. Tick now shows a second code. Scan it to open the page. Enter the Wi-Fi network and the
   computer's address, and save.

Tick joins the network by itself from now on, up to four different ones. The computer must be
in the same network. Touching the screen and letting go closes any code. Holding the setup
code for five seconds forgets all networks. A worried face means that the setup network did
not start or the networks could not be erased.

| Mark near the top | Meaning |
|---|---|
| Hollow ring | No network, or no backend |
| Three dots | Connecting |
| Dot | Ready |

Only 2.4 GHz networks with WPA2 work; for an iPhone hotspot, turn on "Maximize
Compatibility". Networks with a login page, like many at schools, do not work. Tick also needs
a time server (UDP port 123) to check the certificate.

The log shows times, signal strength, and free memory, but never network names, passwords,
addresses, the credential, or sound.

## Audio log

While Tick listens, the serial log shows four lines per second: RMS and peak
(1.0 is full scale), dBFS, the noise floor, and the voice level from 0 to 1. The
first hold after a restart starts with about 0.3 seconds of calibration. After a
recording come its length, loudness, and gain, and after playback the real sample
rate. Audio samples are never logged or saved. The recording stays in PSRAM
until the reply has replaced it, and that is erased after it was played.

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
