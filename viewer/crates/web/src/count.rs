//! How much memory is in use, for measuring only: what WebAssembly has taken it never gives back, so its size tells of the worst moment alone.
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

static NOW: AtomicUsize = AtomicUsize::new(0);
static MOST: AtomicUsize = AtomicUsize::new(0);
struct Counted;
#[global_allocator]
static ALL: Counted = Counted;

fn more(n: usize) {
    MOST.fetch_max(NOW.fetch_add(n, Relaxed) + n, Relaxed);
}
// SAFETY: everything goes on to the usual allocator as it came.
unsafe impl GlobalAlloc for Counted {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        more(l.size());
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        more(l.size());
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        NOW.fetch_sub(l.size(), Relaxed);
        unsafe { System.dealloc(p, l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, to: usize) -> *mut u8 {
        // (while it moves both are there)
        more(to);
        let q = unsafe { System.realloc(p, l, to) };
        NOW.fetch_sub(if q.is_null() { to } else { l.size() }, Relaxed);
        q
    }
}
/// In use now, and the most there ever was at once.
pub fn used() -> [usize; 2] {
    [NOW.load(Relaxed), MOST.load(Relaxed)]
}
