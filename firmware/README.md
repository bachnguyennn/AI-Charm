# Tick firmware

Shows Tick's blinking face on the Waveshare ESP32-S3-Touch-LCD-1.85 and logs
over the built-in USB serial port. Tick looks at your finger while you touch the
screen. Audio, Wi-Fi, and battery control are not configured.

At every start it shows red, green, blue, white, and black for 2 seconds each,
then a geometry pattern for 10 seconds, then Tick. In the pattern, red is at the
top, green right, blue at the bottom, and yellow left, with a white rim and no
magenta visible.

- `src/lcd.rs`: ST77916 display driver
- `src/touch.rs`: CST816 touch driver
- `src/expander.rs`: LCD and touch reset lines
- `src/panel_init.rs`: Waveshare's register setup for this panel variant
- `src/test_pattern.rs`: screen test pictures
- `src/main.rs`: pins, startup, and frame loop

The face itself comes from `../src/` (`character.rs`, `eyes.rs`, `animation.rs`,
`geometry.rs`), shared with the desktop simulator. Those files must stay free of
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
