//! Lock-Free Generational Handle Registry for FFM Native Objects.
//!
//! Replaces raw pointer casts (`u64 as *const T`) across the C ABI with validated generational
//! handles (`(generation << 16) | (slot_index + 1)`):
//! - **Wait-free, zero-write hot reads**: `get()` performs only `Acquire`/`Relaxed` atomic loads
//!   (no cache-line bouncing across multi-threaded chunk workers; safe for `Linker.Option.critical(false)`).
//! - **Zero Use-After-Free / Double-Free / Wild-Pointer UB**: Invalid, forged, or already-freed
//!   handles return `None` safely. Freed allocations enter a quiescent graveyard and are dropped
//!   only after a grace period orders of magnitude longer than any leaf math call.

use std::ptr;
use std::sync::Mutex;
use std::sync::atomic::{AtomicPtr, AtomicU32, Ordering};
use std::time::{Duration, Instant};

const MAX_SLOTS: usize = 4096;
/// Leaf FFM math kernels complete in <10 µs; a 5-second grace period guarantees every in-flight
/// wait-free reader finishes long before the allocation is reclaimed.
const RECLAIM_GRACE: Duration = Duration::from_secs(5);

struct Slot<T> {
    /// `0` = empty; non-zero = active generation tag matching the upper bits of an issued handle.
    generation: AtomicU32,
    ptr: AtomicPtr<T>,
}

impl<T> Slot<T> {
    fn empty() -> Self {
        Self {
            generation: AtomicU32::new(0),
            ptr: AtomicPtr::new(ptr::null_mut()),
        }
    }
}

struct RetiredPtr<T> {
    ptr: *mut T,
    retired_at: Instant,
}

// SAFETY: `RetiredPtr` owns a heap-allocated `Box<T>` detached from all live slots;
// `T: Send + Sync` ensures dropping it on any thread after the grace period is sound.
unsafe impl<T: Send> Send for RetiredPtr<T> {}

struct WriterState<T> {
    next_gen: u32,
    free_list: Vec<usize>,
    graveyard: Vec<RetiredPtr<T>>,
}

/// Wait-free read, mutex-serialized write generational handle table.
pub struct HandleTable<T: Send + Sync + 'static> {
    slots: Box<[Slot<T>]>,
    writer: Mutex<WriterState<T>>,
}

impl<T: Send + Sync + 'static> Default for HandleTable<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: Send + Sync + 'static> HandleTable<T> {
    pub fn new() -> Self {
        let mut slots = Vec::with_capacity(MAX_SLOTS);
        for _ in 0..MAX_SLOTS {
            slots.push(Slot::empty());
        }
        let free_list = (0..MAX_SLOTS).rev().collect();
        Self {
            slots: slots.into_boxed_slice(),
            writer: Mutex::new(WriterState {
                next_gen: 1,
                free_list,
                graveyard: Vec::new(),
            }),
        }
    }

    #[inline(always)]
    fn encode(idx: usize, generation: u32) -> u64 {
        ((generation as u64) << 16) | ((idx as u64) + 1)
    }

    #[inline(always)]
    fn decode(handle: u64) -> Option<(usize, u32)> {
        if handle == 0 {
            return None;
        }
        let low = (handle & 0xFFFF) as usize;
        if low == 0 || low > MAX_SLOTS {
            return None;
        }
        let generation = (handle >> 16) as u32;
        if generation == 0 || (handle >> 48) != 0 {
            return None;
        }
        Some((low - 1, generation))
    }

    fn drain_graveyard(state: &mut WriterState<T>, now: Instant) {
        let mut i = 0;
        while i < state.graveyard.len() {
            if now.duration_since(state.graveyard[i].retired_at) >= RECLAIM_GRACE {
                let item = state.graveyard.swap_remove(i);
                // SAFETY: `item.ptr` came from `Box::into_raw` and its slot generation was cleared
                // at least `RECLAIM_GRACE` ago, after all leaf readers exited.
                unsafe {
                    drop(Box::from_raw(item.ptr));
                }
            } else {
                i += 1;
            }
        }
    }

    /// Insert a value and return a non-zero generational handle (`0` if the table is full).
    pub fn insert(&self, value: T) -> u64 {
        let mut state = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        Self::drain_graveyard(&mut state, Instant::now());

        let Some(idx) = state.free_list.pop() else {
            return 0;
        };

        let mut generation = state.next_gen;
        state.next_gen = state.next_gen.wrapping_add(1);
        if state.next_gen == 0 {
            state.next_gen = 1;
        }
        if generation == 0 {
            generation = 1;
        }

        let raw = Box::into_raw(Box::new(value));
        let slot = &self.slots[idx];
        slot.ptr.store(raw, Ordering::Relaxed);
        slot.generation.store(generation, Ordering::Release);
        Self::encode(idx, generation)
    }

    /// Wait-free, zero-allocation lookup for leaf FFM math kernels.
    ///
    /// # Safety
    /// Caller must only invoke this inside a bounded leaf function completing well within `RECLAIM_GRACE`.
    #[inline(always)]
    pub unsafe fn with_ref<R>(&self, handle: u64, f: impl FnOnce(&T) -> R) -> Option<R> {
        let (idx, expected_gen) = Self::decode(handle)?;
        let slot = &self.slots[idx];
        if slot.generation.load(Ordering::Acquire) != expected_gen {
            return None;
        }
        let ptr = slot.ptr.load(Ordering::Relaxed);
        if ptr.is_null() {
            return None;
        }
        // Re-check generation to ensure slot was not recycled between reading `generation` and `ptr`.
        if slot.generation.load(Ordering::Acquire) != expected_gen {
            return None;
        }
        // SAFETY: `ptr` points to an immutable `T` valid for at least `RECLAIM_GRACE`.
        Some(f(unsafe { &*ptr }))
    }

    /// Remove and retire a handle safely. Double-free or invalid handles are harmless no-ops.
    pub fn remove(&self, handle: u64) -> bool {
        let Some((idx, expected_gen)) = Self::decode(handle) else {
            return false;
        };
        let mut state = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        Self::drain_graveyard(&mut state, now);

        let slot = &self.slots[idx];
        if slot.generation.load(Ordering::Acquire) != expected_gen {
            return false;
        }
        // Invalidate slot immediately so no new readers can obtain this pointer.
        slot.generation.store(0, Ordering::Release);
        let raw = slot.ptr.swap(ptr::null_mut(), Ordering::AcqRel);
        state.free_list.push(idx);
        if !raw.is_null() {
            state.graveyard.push(RetiredPtr {
                ptr: raw,
                retired_at: now,
            });
            return true;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generational_handles_reject_invalid_and_double_free() {
        let table: HandleTable<u64> = HandleTable::new();
        assert!(unsafe { table.with_ref(0, |v| *v) }.is_none());
        assert!(unsafe { table.with_ref(0xDEAD_BEEF_CAFE_BABE, |v| *v) }.is_none());

        let h1 = table.insert(42);
        assert_ne!(h1, 0);
        assert_eq!(unsafe { table.with_ref(h1, |v| *v) }, Some(42));

        assert!(table.remove(h1));
        assert!(!table.remove(h1)); // Double-free safely ignored
        assert!(unsafe { table.with_ref(h1, |v| *v) }.is_none());

        // Re-inserting into the recycled slot issues a distinct generation handle
        let h2 = table.insert(99);
        assert_ne!(h2, h1);
        assert!(unsafe { table.with_ref(h1, |v| *v) }.is_none());
        assert_eq!(unsafe { table.with_ref(h2, |v| *v) }, Some(99));
        assert!(table.remove(h2));
    }
}
