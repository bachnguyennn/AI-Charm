//! Keeps the Wi-Fi networks in flash while the board is off. They can be read by
//! anybody who has the board and a cable, see `docs/DECISIONS.md`.

use crate::setup::{RECORD_BYTES, Settings};
use esp_bootloader_esp_idf::partitions::{
    DataPartitionSubType, PARTITION_TABLE_MAX_LEN, PartitionType, read_partition_table,
};
use esp_hal::flash::{Config, Flash};
use log::{info, warn};

const SECTOR: u32 = 4096;
const WORDS: usize = RECORD_BYTES / 4;

/// Two copies at the end of the `nvs` partition. Saving replaces the older one, so that
/// a power cut in that moment only loses the new settings.
pub struct Store {
    flash: Flash<'static, esp_hal::Blocking>,
    copies: Option<[u32; 2]>,
    /// The newest copy and its number.
    newest: (usize, u32),
}

impl Store {
    pub fn open(flash: esp_hal::peripherals::FLASH<'static>) -> (Self, Settings) {
        // Both cores run from flash. The driver stops the other one during every access.
        let mut flash = Flash::new(flash, Config::default()).unwrap();
        let mut table = [0; PARTITION_TABLE_MAX_LEN];
        let nvs = PartitionType::Data(DataPartitionSubType::Nvs);
        let copies = read_partition_table(&mut flash, &mut table)
            .and_then(|table| table.find_partition(nvs))
            .ok()
            .flatten()
            .filter(|nvs| nvs.len() >= 2 * SECTOR)
            .map(|nvs| nvs.offset() + nvs.len())
            .map(|end| [end - 2 * SECTOR, end - SECTOR]);
        if copies.is_none() {
            warn!("There is no place to save Wi-Fi networks");
        }
        let mut store = Self {
            flash,
            copies,
            newest: (1, 0),
        };
        let mut settings = Settings::default();
        for index in 0..2 {
            if let Some((number, found)) = store.read(index)
                && number > store.newest.1
            {
                store.newest = (index, number);
                settings = found;
            }
        }
        info!("{} saved Wi-Fi networks", settings.networks.len());
        (store, settings)
    }

    fn read(&mut self, index: usize) -> Option<(u32, Settings)> {
        let mut words = [0u32; WORDS];
        self.flash.read(self.copies?[index], &mut words).ok()?;
        let mut record = [0; RECORD_BYTES];
        for (bytes, word) in record.as_chunks_mut().0.iter_mut().zip(words) {
            *bytes = word.to_ne_bytes();
        }
        Settings::decode(&record)
    }

    /// Stops both cores for about 0.1 seconds. Returns whether the settings are safe.
    pub fn save(&mut self, settings: &Settings) -> bool {
        let Some(copies) = self.copies else {
            return false;
        };
        let (index, number) = (1 - self.newest.0, self.newest.1 + 1);
        let start = copies[index];
        let mut words = [0u32; WORDS];
        for (word, bytes) in words.iter_mut().zip(settings.encode(number).as_chunks().0) {
            *word = u32::from_ne_bytes(*bytes);
        }
        // SAFETY: this sector is in the settings partition, which holds no code.
        let is_written = unsafe {
            self.flash.erase(start, start + SECTOR).is_ok()
                && self.flash.write(start, &words).is_ok()
        };
        let is_saved = is_written && self.read(index).is_some_and(|(_, read)| read == *settings);
        if is_saved {
            self.newest = (index, number);
        }
        is_saved
    }

    /// Removes both copies, so that no old password stays in flash. Returns whether it
    /// worked. If not, the next save still counts as newer than what is left.
    pub fn forget(&mut self) -> bool {
        let Some([start, _]) = self.copies else {
            return false;
        };
        // SAFETY: as above.
        let is_erased = unsafe { self.flash.erase(start, start + 2 * SECTOR).is_ok() };
        if is_erased {
            self.newest = (1, 0);
        }
        is_erased
    }
}
