# Hardware status

## Target

Intended board: Waveshare ESP32-S3-Touch-LCD-1.85, SKU 28514 (touch model).
A connected board was checked over USB on 2026-12-31: ESP32-S3 revision v0.2,
16 MB flash, 8 MB PSRAM. Its factory image is Waveshare's own
`ESP32-S3-Touch-LCD-1.85-Test`, which confirms the board model. The board
revision (V1, V2, or V2.1) has not been identified; Waveshare states that all
three use the same programs. See [firmware/README.md](../firmware/README.md) for flashing and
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
LRCK GPIO38, BCK GPIO48. The audio pins are documentation references only,
not project firmware settings.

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

## Not implemented or verified

- No physical audio, Wi-Fi, battery, charging, or power tests.
- No confirmed board revision or physical schematic comparison.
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
- [Waveshare SKU 28514 product page](https://www.waveshare.com/esp32-s3-touch-lcd-1.85.htm?sku=28514)
- [Rust on ESP documentation](https://docs.espressif.com/projects/rust/)
