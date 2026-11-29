use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

const UNLIMITED: usize = usize::MAX;
static REMAINING: AtomicUsize = AtomicUsize::new(UNLIMITED);

struct WorkerBudget;

#[global_allocator]
static ALLOCATOR: WorkerBudget = WorkerBudget;

pub(super) fn limit_worker() {
    REMAINING.store(192 * 1024 * 1024, Ordering::Relaxed);
}

fn reserve(size: usize) -> bool {
    let mut remaining = REMAINING.load(Ordering::Relaxed);
    while remaining != UNLIMITED {
        let Some(after) = remaining.checked_sub(size) else { return false };
        match REMAINING.compare_exchange_weak(remaining, after, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => break,
            Err(actual) => remaining = actual,
        }
    }
    true
}

// SAFETY: successful allocations and frees keep the system allocator's layout and pointer contracts.
unsafe impl GlobalAlloc for WorkerBudget {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !reserve(layout.size()) {
            return std::ptr::null_mut();
        }
        // SAFETY: the caller supplies the layout required by GlobalAlloc.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if !reserve(layout.size()) {
            return std::ptr::null_mut();
        }
        // SAFETY: the caller supplies the layout required by GlobalAlloc.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        if !reserve(size) {
            return std::ptr::null_mut();
        }
        // SAFETY: pointer, layout and size are unchanged from the caller.
        unsafe { System.realloc(ptr, layout, size) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller supplies a live system allocation and its original layout.
        unsafe { System.dealloc(ptr, layout) }
    }
}
