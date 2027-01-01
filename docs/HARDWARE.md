# Hardware status

## Target

Intended board: Waveshare ESP32-S3-Touch-LCD-1.85, SKU 28514 (touch model).
A connected board was checked over USB on 2026-12-31: ESP32-S3 revision v0.2,
16 MB flash, 8 MB PSRAM. Its factory image is Waveshare's own
`ESP32-S3-Touch-LCD-1.85-Test`, which confirms the board model. The board is
revision 2.1, read from its back by the user. Waveshare states that V1, V2, and V2.1
use the same programs. See [firmware/README.md](../firmware/README.md) for flashing and
factory restoration.

Waveshare's current product documentation describes V1, V2, and V2.1 versions
and states that their example programs are compatible. It identifies shipped
revision by the rear silkscreen; inspect the actual board before choosing a
firmware configuration. Do not confuse SKU 28514 with the non-touch SKU 28511
or 1.85B/1.85C variants.

## Officially documented hardware (not yet verified on a physical unit)

| Component | Official documentation |
|---|---|
| MCU | ESP32-S3R8, dual-core Xtensa LX7 |
| LCD | 360 x 360 TFT, ST77916, QSPI connections documented by vendor |
| Touch | CST816, I2C, touch-version only |
| GPIO expander | TCA9554PWR |
| Motion sensor | QMI8658 |
| RTC | PCF85063 |
| Audio | PCM5101 DAC, amplifier, onboard microphone |
| Memory | 16 MB flash, 8 MB PSRAM |

Waveshare documents LCD data pins GPIO46/45/42/41, clock GPIO40, chip select
GPIO21, TE GPIO18, backlight GPIO5; LCD reset uses expander EXIO2. Touch uses
SDA GPIO1, SCL GPIO3, interrupt GPIO4, reset EXIO1. Microphone signals are
listed as WS GPIO2, SCK GPIO15, SD GPIO39. Speaker/DAC signals are DIN GPIO47,
LRCK GPIO38, BCK GPIO48.

## LCD configuration used by the firmware

| Function | Pin | Evidence |
|---|---|---|
| QSPI data 0-3 | GPIO46, 45, 42, 41 | Schematic, vendor code, factory image |
| QSPI clock | GPIO40 | Schematic, vendor code, factory image |
| Chip select | GPIO21 | Schematic, vendor code |
| Reset | EXIO2 on the TCA9554 (I2C 0x20, SDA GPIO11, SCL GPIO10) | Schematic, vendor code |
| Backlight | GPIO5, active high | Schematic, vendor code |
| Panel power | Always on from 3.3 V, no control pin | Schematic |

Waveshare ships two panel variants with different register setups. This board's
panel ID reads `00 02 7F 7F`. The firmware supports only that variant and leaves
the screen off for any other ID. The tearing signal (GPIO18) is not used.

The user confirmed colors, orientation, edge alignment, and Tick's face on the
physical screen on 2026-12-31.

## Touch configuration used by the firmware

CST816 at I2C address 0x15 (chip ID `0xB5`), SDA GPIO1, SCL GPIO3, reset EXIO1.
The schematic and vendor code agree on these. The firmware polls once per frame,
so the interrupt pin (GPIO4) is not used. Coordinates match the screen without
rotation or mirroring, confirmed by the user on 2026-12-31.

## Microphone configuration used by the firmware

I2S1 as master: WS GPIO2, SCK GPIO15, SD GPIO39, no MCLK. Philips format, 24-bit
samples in 32-bit slots, 16 kHz, 1.024 MHz clock. The schematic and both vendor
examples agree on the pins.

The board revision may change the microphone, but not these settings:

| | MSM261S4030H0R (older) | ICS-43434 (newer) |
|---|---|---|
| Format | I2S, 24 bits, 64 clocks per frame | Same |
| 16 kHz allowed | Yes, clock 1.0 to 4.0 MHz | Yes, 6.25 to 18.75 kHz mode |
| Slot | Right, L/R tied to 3.3 V (V1 schematic) | Right, L/R tied to 3.3 V (V2.1 schematic) |

The firmware reads both slots and uses the one with a signal. On this board that
is the right one. The V2.1 schematic shows the
ICS-43434.

Measured on this board on 2026-12-31, during a 12.7 second hold:

| Measurement | Result |
|---|---|
| Sample rate | 15,997 Hz |
| Dropped audio buffers | 0 |
| Audio work per frame | 220 us average, 450 us at most |
| Oldest sound when it reaches the screen | 46 ms at most |
| Frame rate | 60 fps; frame work 14.8 ms at most, limit 16.7 ms |
| Internal RAM | 61 KB static, 16 KB of it for audio; 4.4 KB of stack at most |
| Background noise | about -61 dBFS |
| Voice | about -41 to -14 dBFS |

Levels are measured after a 200 Hz high-pass filter. 0 dBFS is digital full
scale, so these are not sound pressure levels.

## Speaker configuration used by the firmware

| Item | Value | Evidence |
|---|---|---|
| Pins | I2S0 as master: DIN GPIO47, LRCK GPIO38, BCK GPIO48, no MCLK | Schematic, both vendor examples |
| Converter | PCM5101A, Philips format (FMT tied low), never muted by a pin (XSMT tied high) | Schematic, TI datasheet |
| Clock | 1.024 MHz: at 16 kHz the converter only accepts 64 clocks per sample | TI datasheet, table 11 |
| Format | 16-bit samples in 32-bit slots, the same sound on both sides | |
| Amplifier | APA2068, always on: SHUTDOWN tied high, MUTE tied low | Schematic, Anpec datasheet |
| Volume | Trimmer (small knob) beside the USB port. +14 dB at most; more than a quarter of its range is silent | Schematic, Anpec datasheet |
| Connector | 4 pins, marked `SPK`, for the included 8 ohm 2 W speaker | Schematic, vendor picture |

No GPIO can mute or switch off the amplifier. The converter mutes itself after
1024 silent samples, so the firmware sends silence before it stops the clock. The
microphone uses I2S1 and DMA channel 1, the speaker I2S0 and DMA channel 2, and the
LCD DMA channel 0, so they do not share anything.

Measured on this board on 2026-12-31, with recordings of 2 to 7 seconds:

| Measurement | Result |
|---|---|
| Recording | 15,987 to 15,997 Hz, 0 dropped buffers, 0 clipped samples |
| Playback | 15,983 to 15,995 Hz, no gaps |
| From a tap to the end of the sound | About 0.1 s |
| From letting go to sound | 650 ms, of which 600 ms are Tick thinking on purpose |
| Audio work per frame | Recording 515 us average, 1,022 us at most; playback 270 and 395 us |
| Frame rate | 60 fps; frame work 15.1 ms at most in a conversation, limit 16.7 ms |
| Memory | 480,000 bytes of PSRAM for the recording; 48,256 bytes of internal DMA buffers for screen, microphone, and speaker; 12.1 KB of stack at most |
| Room, letting go, voice | -84, -71, and -43 to -31 dBFS |

Four recordings without speech were not played. The user heard the test tone and the
repeated voice, and reported no crackling or hiss. The 15 second limit has not been
reached on the board yet; the longest recording was 7 seconds.

`I2C` and `UART` have similar connectors but carry 3.3 V. Never plug the speaker in
there.

## Wi-Fi and voice turns

Measured on this board on 2026-12-31, about -35 to -47 dBm, with the mock backend on a
computer in the same network:

| Measurement | Result |
|---|---|
| Joining a saved network, with address | 4.4 to 10.9 s |
| Secure connection | 0.57 to 0.59 s, encrypted in software |
| Sending 3.2 s and 1.8 s of sound | 477 and 255 ms |
| From letting go to sound | 1.2 and 1.0 s. A real AI will take longer |
| Microphone with Wi-Fi on | 15,985 to 15,996 Hz, 0 dropped buffers |
| Playback with Wi-Fi on | 16,017 to 16,021 Hz, no gaps |
| Frame rate | 60 fps. Single frames of 72 to 91 ms when a setup code appears |
| Fast heap free | About 81 KB, and at least 14 KB while a secure connection is open. It comes back every time |
| Stacks | 13.0 of 86.4 KB, and 12.0 of 24.6 KB for the network |
| Waiting for a server that does not answer | Gives up after 30.0 s |

## Battery: not connected, not tested

Everything here comes from schematics and datasheets. The firmware uses no battery
pin. This board is revision 2.1. **Read the version on the back of any other board before
connecting a battery.**

| Marking | Charging current | 1000 mAh battery |
|---|---|---|
| None (V1) | 2 A (R8 = 82K) | **Do not charge it on this board.** 2C is twice the usual limit |
| 2.0 | Not published, assume 2 A | **Do not charge it on this board** until R8 is known |
| 2.1 (**this board**) | 0.5 A (R8 = 360K) | Fine if its datasheet allows 0.5 A or more |

Only the resistor R8 sets the current. Firmware cannot change it.

| Item | Value |
|---|---|
| Battery | One protected 3.7 V LiPo cell, charged to 4.2 V (4.16 to 4.24 V) by an ETA6098 |
| Connector | `BAT`, MX1.25 with 2 pins. With the USB port at the bottom, + is left and - is right |
| Reversed battery | V1 has no protection, V2 probably none, V2.1 has it |
| Battery temperature | Not monitored by the charger |
| Voltage | GPIO8 (ADC1 channel 7) through a 200K/100K divider: a third of the battery voltage |
| Battery level | No fuel gauge. Voltage gives only a rough level, about 0.03 V accurate at best |
| Charging, USB, battery present | Not visible to firmware. Only the `CHG` light shows charging. Without a battery the voltage probably looks like a full one |
| USB and battery together | USB runs the board and charges the battery. After unplugging, the battery takes over only while GPIO7 is high |
| Power button | GPIO6, low while pressed. Firmware must hold GPIO7 high to stay on after it is released; low switches off |
| Speaker | The amplifier needs 4.5 to 5.5 V, so on battery (3.0 to 4.2 V) it is outside its specification |
| Sleep | The amplifier cannot be switched off and uses about 9 mA, so sleeping saves little. Switch off with GPIO7 for storage |
| Wake-up | Touch (GPIO4) and power button (GPIO6) can wake the chip; not tested |

Battery wires have no standard order. Before the first connection, with USB
unplugged, measure the plug with a multimeter: + must meet the + mark on the board.
Charge it the first time while you watch, and stop if it gets warm.

Runtime is unknown. It needs a measurement of the current at the battery connector.

## Not implemented or verified

- Wi-Fi range, current, and heat are not measured.
- No physical battery, charging, or power tests.
- No physical comparison of the board with its schematic.
- No claims about usable battery percentage or runtime.

## Before firmware work

1. Read the rear board silkscreen and confirm SKU 28514.
2. Download the matching manufacturer schematic and examples.
3. Re-check the controller, GPIO expander use, and revision notes against the
   actual board.
4. Establish a separate ESP32-S3 build target without forcing that target on
   desktop builds.
5. Test USB flashing, display, touch, microphone, speaker, network, and power
   independently before integrating them.

References:

- [Waveshare product documentation](https://docs.waveshare.com/ESP32-S3-Touch-LCD-1.85)
- [Waveshare wiki](https://www.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.85)
- [MSM261S4030H0R datasheet](https://www.waveshare.com/w/upload/0/01/MSM261S4030H0R.pdf)
- [ICS-43434 datasheet](https://cdn.sparkfun.com/assets/a/9/c/9/1/DS-000069-ICS-43434-v1.2.pdf)
- [Waveshare SKU 28514 product page](https://www.waveshare.com/esp32-s3-touch-lcd-1.85.htm?sku=28514)
- [Waveshare schematic, V1](https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.85/ESP32-S3-Touch-LCD-1.85.pdf)
- [Waveshare schematic, V2.1](https://files.waveshare.com/wiki/ESP32-S3-Touch-LCD-1.85/ESP32-S3-Touch-LCD-1.85_V2.1.pdf)
- [ETA6098 charger datasheet](https://files.waveshare.com/wiki/common/ETA6098.pdf)
- [PCM5101A converter datasheet](https://www.ti.com/lit/ds/symlink/pcm5101a.pdf)
- [APA2068 amplifier datasheet](https://files.waveshare.com/upload/3/31/APA2068KAI-TRG.pdf)
- [Rust on ESP documentation](https://docs.espressif.com/projects/rust/)
