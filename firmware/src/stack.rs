//! Measures how much stack the firmware has really used.

const MARK: u32 = 0x5449_434B;
/// Leaves the guard word at the end of the stack alone.
const SKIPPED_BYTES: usize = 256;

unsafe extern "C" {
    static _stack_end_cpu0: u32; // the lowest address
    static _stack_start_cpu0: u32;
}

fn lowest() -> *mut u32 {
    (&raw const _stack_end_cpu0)
        .cast_mut()
        .wrapping_byte_add(SKIPPED_BYTES)
}

/// Marks the unused stack. Call once, early in `main`.
// Inlined, `here` would be inside the large frame of `main`, and the marks would
// overwrite its other variables.
#[inline(never)]
pub fn mark() {
    let here = 0u32;
    let end = (&raw const here).wrapping_byte_sub(1024);
    let mut address = lowest();
    while address.cast_const() < end {
        // SAFETY: this is stack memory well below every live stack frame.
        unsafe { address.write_volatile(MARK) };
        address = address.wrapping_add(1);
    }
}

/// Returns the most bytes used so far and the size of the stack.
pub fn usage() -> (usize, usize) {
    let top = &raw const _stack_start_cpu0;
    let mut address = lowest().cast_const();
    // SAFETY: the addresses stay inside the stack, which is always readable.
    while address < top && unsafe { address.read_volatile() } == MARK {
        address = address.wrapping_add(1);
    }
    let size = top as usize - (&raw const _stack_end_cpu0) as usize;
    (top as usize - address as usize, size)
}
