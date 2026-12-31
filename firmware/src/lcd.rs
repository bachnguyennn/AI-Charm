//! ST77916 display driver for the Waveshare ESP32-S3-Touch-LCD-1.85.
//!
//! The pin map is in `main.rs`. It matches Waveshare's schematic, its example
//! code, and the factory image read from this board.

use crate::panel_init::PANEL_INIT;
use esp_hal::{
    Blocking,
    delay::Delay,
    dma::DmaTxBuf,
    i2c::master::I2c,
    spi::{
        Error,
        master::{Address, Command, Config, DataMode, Spi, SpiDma},
    },
    time::Rate,
};

pub const WIDTH: usize = 360;
pub const HEIGHT: usize = 360;

const ROWS_PER_TRANSFER: usize = 40;
pub const TRANSFER_BYTES: usize = WIDTH * ROWS_PER_TRANSFER * 2;

const EXPANDER_ADDRESS: u8 = 0x20;
const EXPANDER_OUTPUT: u8 = 0x01;
const EXPANDER_CONFIG: u8 = 0x03;
const LCD_RESET_BIT: u8 = 1 << 1; // EXIO2

const OPCODE_WRITE: u16 = 0x02;
const OPCODE_READ: u16 = 0x0B;
const OPCODE_WRITE_PIXELS: u16 = 0x32;

/// ID of the panel variant that `PANEL_INIT` is written for.
const SUPPORTED_PANEL: [u8; 4] = [0x00, 0x02, 0x7F, 0x7F];

#[derive(Clone, Copy)]
pub struct Area {
    pub left: usize,
    pub top: usize,
    pub right: usize,
    pub bottom: usize,
}

pub const FULL_SCREEN: Area = Area {
    left: 0,
    top: 0,
    right: WIDTH,
    bottom: HEIGHT,
};

/// Resets the panel through the I2C expander, leaving its other pins alone.
pub fn reset_panel(i2c: &mut I2c<'_, Blocking>) -> Result<(), esp_hal::i2c::master::Error> {
    let delay = Delay::new();
    let mut register = [0];
    i2c.write_read(EXPANDER_ADDRESS, &[EXPANDER_OUTPUT], &mut register)?;
    let released = register[0] | LCD_RESET_BIT;
    i2c.write(EXPANDER_ADDRESS, &[EXPANDER_OUTPUT, released])?;
    i2c.write_read(EXPANDER_ADDRESS, &[EXPANDER_CONFIG], &mut register)?;
    i2c.write(
        EXPANDER_ADDRESS,
        &[EXPANDER_CONFIG, register[0] & !LCD_RESET_BIT],
    )?;
    i2c.write(
        EXPANDER_ADDRESS,
        &[EXPANDER_OUTPUT, released & !LCD_RESET_BIT],
    )?;
    delay.delay_millis(10);
    i2c.write(EXPANDER_ADDRESS, &[EXPANDER_OUTPUT, released])?;
    delay.delay_millis(120);
    Ok(())
}

/// Reads the panel ID the way Waveshare's example does: slowly, on SIO1.
pub fn read_panel_id(spi: &mut Spi<'_, Blocking>) -> Result<[u8; 4], Error> {
    let mut id = [0; 4];
    spi.half_duplex_read(
        DataMode::SingleTwoDataLines,
        Command::_8Bit(OPCODE_READ, DataMode::Single),
        Address::_24Bit(0x04 << 8, DataMode::Single),
        0,
        &mut id,
    )?;
    Ok(id)
}

pub fn is_supported(panel_id: [u8; 4]) -> bool {
    panel_id == SUPPORTED_PANEL
}

pub fn id_read_config() -> Config {
    Config::default().with_frequency(Rate::from_mhz(3))
}

pub fn pixel_config() -> Config {
    Config::default().with_frequency(Rate::from_mhz(40))
}

pub struct Lcd {
    // Always `Some` between calls; a DMA transfer owns it while it runs.
    bus: Option<(SpiDma<'static, Blocking>, DmaTxBuf)>,
}

impl Lcd {
    pub fn new(spi: SpiDma<'static, Blocking>, buffer: DmaTxBuf) -> Result<Self, Error> {
        let delay = Delay::new();
        let mut lcd = Self {
            bus: Some((spi, buffer)),
        };
        lcd.command(0x01, &[0x00])?; // software reset
        delay.delay_millis(120);
        lcd.command(0x36, &[0x00])?; // no rotation or mirroring, RGB order
        lcd.command(0x3A, &[0x55])?; // RGB565
        for (command, parameters) in PANEL_INIT {
            lcd.command(*command, parameters)?;
        }
        lcd.command(0x21, &[0x00])?; // inversion on, as this panel needs
        lcd.command(0x11, &[0x00])?; // leave sleep
        delay.delay_millis(120);
        lcd.command(0x29, &[0x00])?; // display on
        Ok(lcd)
    }

    /// Sends `area` of a `WIDTH`-wide 0x00RRGGBB frame to the panel.
    pub fn draw(&mut self, frame: &[u32], area: Area) -> Result<(), Error> {
        for top in (area.top..area.bottom).step_by(ROWS_PER_TRANSFER) {
            let bottom = (top + ROWS_PER_TRANSFER).min(area.bottom);
            self.command(0x2A, &range(area.left, area.right))?;
            self.command(0x2B, &range(top, bottom))?;

            let (_, buffer) = self.bus.as_mut().unwrap();
            let length = (bottom - top) * (area.right - area.left) * 2;
            buffer.set_length(length);
            let pixels = frame[top * WIDTH..bottom * WIDTH]
                .chunks_exact(WIDTH)
                .flat_map(|row| &row[area.left..area.right]);
            for (bytes, &pixel) in buffer.as_mut_slice().chunks_exact_mut(2).zip(pixels) {
                bytes.copy_from_slice(&rgb565(pixel).to_be_bytes());
            }
            self.send(OPCODE_WRITE_PIXELS, 0x2C, DataMode::Quad, length)?;
        }
        Ok(())
    }

    fn command(&mut self, command: u8, parameters: &[u8]) -> Result<(), Error> {
        self.bus.as_mut().unwrap().1.fill(parameters);
        self.send(OPCODE_WRITE, command, DataMode::Single, parameters.len())
    }

    fn send(
        &mut self,
        opcode: u16,
        command: u8,
        data_mode: DataMode,
        length: usize,
    ) -> Result<(), Error> {
        let (spi, buffer) = self.bus.take().unwrap();
        let transfer = spi.half_duplex_write_buffer(
            data_mode,
            Command::_8Bit(opcode, DataMode::Single),
            Address::_24Bit(u32::from(command) << 8, DataMode::Single),
            0,
            length,
            buffer,
        );
        let (bus, result) = match transfer {
            Ok(transfer) => (transfer.wait(), Ok(())),
            Err((error, spi, buffer)) => ((spi, buffer), Err(error)),
        };
        self.bus = Some(bus);
        result
    }
}

/// Encodes a half-open pixel range as the inclusive range the panel expects.
fn range(start: usize, end: usize) -> [u8; 4] {
    let [a, b] = (start as u16).to_be_bytes();
    let [c, d] = (end as u16 - 1).to_be_bytes();
    [a, b, c, d]
}

const fn rgb565(color: u32) -> u16 {
    (((color >> 8) & 0xF800) | ((color >> 5) & 0x07E0) | ((color >> 3) & 0x001F)) as u16
}

const _: () = {
    assert!(rgb565(0x00FF_0000) == 0xF800);
    assert!(rgb565(0x0000_FF00) == 0x07E0);
    assert!(rgb565(0x0000_00FF) == 0x001F);
    assert!(rgb565(0x00FF_FFFF) == 0xFFFF);
};
