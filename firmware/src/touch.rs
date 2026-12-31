//! CST816 touch controller. Reset it through the expander before `Touch::wake`.

use crate::lcd::{HEIGHT, WIDTH};
use esp_hal::{
    Blocking,
    i2c::master::{Error, I2c},
};

const ADDRESS: u8 = 0x15;
const FIRST_DATA_REGISTER: u8 = 0x02;
const CHIP_ID_REGISTER: u8 = 0xA7;
const DISABLE_SLEEP_REGISTER: u8 = 0xFE;

pub struct Touch {
    i2c: I2c<'static, Blocking>,
}

impl Touch {
    pub fn new(i2c: I2c<'static, Blocking>) -> Self {
        Self { i2c }
    }

    /// Returns the chip ID. Call after every reset. Auto-sleep is turned off because
    /// a sleeping controller does not answer when it is polled.
    pub fn wake(&mut self) -> Result<u8, Error> {
        let mut id = [0];
        self.i2c.write_read(ADDRESS, &[CHIP_ID_REGISTER], &mut id)?;
        self.i2c.write(ADDRESS, &[DISABLE_SLEEP_REGISTER, 1])?;
        Ok(id[0])
    }

    /// Returns the touched screen position, or `None` when nothing touches it.
    pub fn read(&mut self) -> Result<Option<(i32, i32)>, Error> {
        let mut data = [0; 5];
        self.i2c
            .write_read(ADDRESS, &[FIRST_DATA_REGISTER], &mut data)?;
        let [points, x_high, x_low, y_high, y_low] = data;
        let x = i32::from(u16::from_be_bytes([x_high & 0x0F, x_low]));
        let y = i32::from(u16::from_be_bytes([y_high & 0x0F, y_low]));
        Ok((points > 0 && x < WIDTH as i32 && y < HEIGHT as i32).then_some((x, y)))
    }
}
