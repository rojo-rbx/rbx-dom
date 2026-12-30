//! Checks that short attribute blobs can't request large allocations.

use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering},
};

use rbx_types::Attributes;

/// Records the size of the largest allocation that was requested.
struct RecordingAllocator;

static LARGEST: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for RecordingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LARGEST.fetch_max(layout.size(), Ordering::Relaxed);
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        LARGEST.fetch_max(layout.size(), Ordering::Relaxed);
        System.alloc_zeroed(layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        LARGEST.fetch_max(new_size, Ordering::Relaxed);
        System.realloc(ptr, layout, new_size)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout)
    }
}

#[global_allocator]
static ALLOCATOR: RecordingAllocator = RecordingAllocator;

// This is a single test because the allocator is shared by the whole process.
#[test]
fn lengths_without_data_do_not_allocate() {
    const CLAIMED_LENGTH: u32 = 10_000_000;
    const LIMIT: usize = 64 * 1024;

    for (name, type_id) in [
        ("BinaryString", 0x02),
        ("NumberSequence", 0x17),
        ("ColorSequence", 0x19),
    ] {
        let mut blob = Vec::new();
        blob.extend(1u32.to_le_bytes()); // attribute count
        blob.extend(1u32.to_le_bytes()); // name length
        blob.push(b'a');
        blob.push(type_id);
        blob.extend(CLAIMED_LENGTH.to_le_bytes());

        LARGEST.store(0, Ordering::Relaxed);
        let result = Attributes::from_reader(blob.as_slice());
        let largest = LARGEST.load(Ordering::Relaxed);

        assert!(result.is_err(), "{} was read without its data", name);
        assert!(largest < LIMIT, "{} allocated {} bytes", name, largest);
    }
}
