//! Process-wide allocation traffic through Rust's global allocator.

use std::alloc::{GlobalAlloc, Layout, System};

use serde::Serialize;

pub struct TrackingAllocator;

/// Successful calls and their requested sizes. Reallocation bytes use the full
/// new request. Free bytes use the freed layout, even if allocated before begin.
/// Native allocations that bypass Rust's global allocator are outside this report.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationReport {
    pub allocations: u64,
    pub allocation_bytes: u64,
    pub reallocations: u64,
    pub reallocation_bytes: u64,
    pub frees: u64,
    pub free_bytes: u64,
    /// Failed allocation, zeroed allocation, and reallocation calls combined.
    pub failed_allocations: u64,
}

#[cfg(feature = "alloc-metrics")]
mod metrics {
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

    use super::*;

    static WINDOW: Window = Window::new();

    // SAFETY: Each allocation operation delegates to System with the original
    // pointer and layout. Counter updates use only atomics and cannot allocate.
    unsafe impl GlobalAlloc for TrackingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            // SAFETY: The GlobalAlloc caller supplies a valid, nonzero layout.
            let result = unsafe { System.alloc(layout) };
            WINDOW.request(&WINDOW.allocations, result, layout.size());
            result
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            // SAFETY: The GlobalAlloc caller supplies a valid, nonzero layout.
            let result = unsafe { System.alloc_zeroed(layout) };
            WINDOW.request(&WINDOW.allocations, result, layout.size());
            result
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            // SAFETY: The caller supplies the original live allocation and layout,
            // with a replacement size valid for the original alignment.
            let result = unsafe { System.realloc(ptr, layout, new_size) };
            WINDOW.request(&WINDOW.reallocations, result, new_size);
            result
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            // SAFETY: The caller supplies a live allocation from System and its layout.
            unsafe { System.dealloc(ptr, layout) };
            WINDOW.free(layout.size());
        }
    }

    /// Start a new sample. Control calls belong to the journey's main thread.
    pub fn begin() {
        WINDOW.begin();
    }

    /// Read cumulative traffic without stopping the sample. Concurrent work can
    /// complete while these counters are being read.
    pub fn snapshot() -> AllocationReport {
        WINDOW.snapshot()
    }

    /// Stop recording and report the sample. Calls racing either sample boundary
    /// can straddle it, since worker threads keep running during measurement.
    pub fn finish() -> AllocationReport {
        WINDOW.finish()
    }

    #[repr(align(64))]
    struct CacheAlignedFlag(AtomicBool);

    #[repr(align(64))]
    struct CacheAlignedCounter(AtomicU64);

    #[repr(align(64))]
    struct Tally {
        calls: AtomicU64,
        bytes: AtomicU64,
    }

    impl Tally {
        const fn new() -> Self {
            Self {
                calls: AtomicU64::new(0),
                bytes: AtomicU64::new(0),
            }
        }

        fn clear(&self) {
            self.calls.store(0, Ordering::Relaxed);
            self.bytes.store(0, Ordering::Relaxed);
        }

        fn add(&self, size: usize) {
            self.bytes.fetch_add(size as u64, Ordering::Relaxed);
            self.calls.fetch_add(1, Ordering::Relaxed);
        }
    }

    struct Window {
        recording: CacheAlignedFlag,
        allocations: Tally,
        reallocations: Tally,
        frees: Tally,
        failed_allocations: CacheAlignedCounter,
    }

    impl Window {
        const fn new() -> Self {
            Self {
                recording: CacheAlignedFlag(AtomicBool::new(false)),
                allocations: Tally::new(),
                reallocations: Tally::new(),
                frees: Tally::new(),
                failed_allocations: CacheAlignedCounter(AtomicU64::new(0)),
            }
        }

        fn begin(&self) {
            self.recording.0.store(false, Ordering::Relaxed);
            self.allocations.clear();
            self.reallocations.clear();
            self.frees.clear();
            self.failed_allocations.0.store(0, Ordering::Relaxed);
            self.recording.0.store(true, Ordering::Relaxed);
        }

        fn request(&self, tally: &Tally, result: *mut u8, size: usize) {
            if self.recording.0.load(Ordering::Relaxed) {
                if result.is_null() {
                    self.failed_allocations.0.fetch_add(1, Ordering::Relaxed);
                } else {
                    tally.add(size);
                }
            }
        }

        fn free(&self, size: usize) {
            if self.recording.0.load(Ordering::Relaxed) {
                self.frees.add(size);
            }
        }

        fn snapshot(&self) -> AllocationReport {
            AllocationReport {
                allocations: self.allocations.calls.load(Ordering::Relaxed),
                allocation_bytes: self.allocations.bytes.load(Ordering::Relaxed),
                reallocations: self.reallocations.calls.load(Ordering::Relaxed),
                reallocation_bytes: self.reallocations.bytes.load(Ordering::Relaxed),
                frees: self.frees.calls.load(Ordering::Relaxed),
                free_bytes: self.frees.bytes.load(Ordering::Relaxed),
                failed_allocations: self.failed_allocations.0.load(Ordering::Relaxed),
            }
        }

        fn finish(&self) -> AllocationReport {
            self.recording.0.store(false, Ordering::Relaxed);
            self.snapshot()
        }
    }

    #[cfg(test)]
    mod tests {
        use std::ptr::{NonNull, null_mut};

        use super::*;

        #[test]
        fn window_tallies_successes_and_failures_and_resets_between_runs() {
            assert_eq!(std::mem::align_of::<Tally>(), 64);
            assert_eq!(std::mem::align_of::<Window>(), 64);

            let window = Window::new();
            let success = NonNull::<u8>::dangling().as_ptr();
            window.request(&window.allocations, success, 900);
            window.free(900);
            assert_eq!(window.snapshot(), AllocationReport::default());

            window.begin();
            window.request(&window.allocations, success, 24);
            window.request(&window.allocations, success, 48);
            window.request(&window.reallocations, success, 96);
            window.request(&window.allocations, null_mut(), 1000);
            window.request(&window.reallocations, null_mut(), 2000);
            window.free(96);
            window.free(64);
            let report = AllocationReport {
                allocations: 2,
                allocation_bytes: 72,
                reallocations: 1,
                reallocation_bytes: 96,
                frees: 2,
                free_bytes: 160,
                failed_allocations: 2,
            };
            assert_eq!(window.snapshot(), report);
            assert_eq!(window.finish(), report);
            window.request(&window.reallocations, success, 800);
            window.free(800);
            assert_eq!(window.snapshot(), report);
            window.begin();
            assert_eq!(window.finish(), AllocationReport::default());
        }

        #[test]
        fn window_counts_traffic_from_multiple_workers() {
            let window = Window::new();
            window.begin();
            std::thread::scope(|scope| {
                for _ in 0..4 {
                    scope.spawn(|| {
                        let success = NonNull::<u8>::dangling().as_ptr();
                        for _ in 0..64 {
                            window.request(&window.allocations, success, 12);
                            window.free(12);
                        }
                    });
                }
            });
            assert_eq!(
                window.finish(),
                AllocationReport {
                    allocations: 256,
                    allocation_bytes: 3072,
                    frees: 256,
                    free_bytes: 3072,
                    ..Default::default()
                }
            );
        }
    }
}

#[cfg(not(feature = "alloc-metrics"))]
mod metrics {
    use super::*;

    // SAFETY: Direct zero-overhead pass-through to the system allocator.
    unsafe impl GlobalAlloc for TrackingAllocator {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            unsafe { System.alloc(layout) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            unsafe { System.alloc_zeroed(layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            unsafe { System.realloc(ptr, layout, new_size) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) };
        }
    }

    pub fn begin() {}

    pub fn snapshot() -> AllocationReport {
        AllocationReport::default()
    }

    pub fn finish() -> AllocationReport {
        AllocationReport::default()
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn disabled_metrics_stub_returns_default_report() {
            begin();
            assert_eq!(snapshot(), AllocationReport::default());
            assert_eq!(finish(), AllocationReport::default());
        }
    }
}

pub use metrics::{begin, finish, snapshot};
