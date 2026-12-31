//! TCA9554 I2C expander, which drives the LCD and touch reset lines.

use esp_hal::{
    Blocking,
    delay::Delay,
    i2c::master::{Error, I2c},
};

const ADDRESS: u8 = 0x20;
const OUTPUT: u8 = 0x01;
const CONFIG: u8 = 0x03;

pub const TOUCH_RESET: u8 = 1 << 0; // EXIO1
pub const LCD_RESET: u8 = 1 << 1; // EXIO2

/// Pulses one active-low reset line, leaving the other expander pins alone.
pub fn pulse_reset(i2c: &mut I2c<'_, Blocking>, line: u8) -> Result<(), Error> {
    let delay = Delay::new();
    let mut register = [0];
    i2c.write_read(ADDRESS, &[OUTPUT], &mut register)?;
    let released = register[0] | line;
    i2c.write(ADDRESS, &[OUTPUT, released])?;
    i2c.write_read(ADDRESS, &[CONFIG], &mut register)?;
    i2c.write(ADDRESS, &[CONFIG, register[0] & !line])?;
    i2c.write(ADDRESS, &[OUTPUT, released & !line])?;
    delay.delay_millis(10);
    i2c.write(ADDRESS, &[OUTPUT, released])?;
    delay.delay_millis(120);
    Ok(())
}
