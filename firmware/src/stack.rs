//! Measures how much of its two stacks the firmware has really used.

use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};

const MARK: u32 = 0x5449_434B;
/// Leaves the guard word at the end of the stack alone.
const SKIPPED_BYTES: usize = 256;

/// The most bytes that the second core has used of its stack.
static SECOND: AtomicUsize = AtomicUsize::new(0);

unsafe extern "C" {
    static _stack_end_cpu0: u32; // the lowest address
    static _stack_start_cpu0: u32;
}

fn fill(bottom: *mut u32, end: *const u32) {
    let mut address = bottom.wrapping_byte_add(SKIPPED_BYTES);
    while address.cast_const() < end {
        // SAFETY: the callers give stack memory that nobody uses yet.
        unsafe { address.write_volatile(MARK) };
        address = address.wrapping_add(1);
    }
}

fn used(bottom: *const u32, size: usize) -> usize {
    let top = bottom.wrapping_byte_add(size);
    let mut address = bottom.wrapping_byte_add(SKIPPED_BYTES);
    // SAFETY: the addresses stay inside the stack, which is always readable.
    while address < top && unsafe { address.read_volatile() } == MARK {
        address = address.wrapping_add(1);
    }
    top as usize - address as usize
}

/// Marks the unused stack. Call once, early in `main`.
// Inlined, `here` would be inside the large frame of `main`, and the marks would
// overwrite its other variables.
#[inline(never)]
pub fn mark() {
    let here = 0u32;
    let end = (&raw const here).wrapping_byte_sub(1024);
    fill((&raw const _stack_end_cpu0).cast_mut(), end);
}

/// Returns the most bytes used so far and the size of the stack.
pub fn usage() -> (usize, usize) {
    let bottom = &raw const _stack_end_cpu0;
    let size = (&raw const _stack_start_cpu0) as usize - bottom as usize;
    (used(bottom, size), size)
}

/// Marks the stack of the second core, before it starts.
pub fn mark_second(bottom: *mut u32, size: usize) {
    fill(bottom, bottom.wrapping_byte_add(size));
}

/// Call on the second core: only the owner may look at a stack that is in use.
pub fn measure_second(bottom: *const u32, size: usize) {
    SECOND.store(used(bottom, size), Relaxed);
}

pub fn second_used() -> usize {
    SECOND.load(Relaxed)
}
