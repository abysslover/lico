//! The allocator trim.

/// Ask the C allocator to return free heap and arena pages to the kernel after a large transient buffer or view is dropped (`MB-06`). Never changes data; a no-op off Linux with glibc.
pub fn trim_heap() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    {
        extern "C" {
            fn malloc_trim(pad: usize) -> i32;
        }
        unsafe {
            let _ = malloc_trim(0);
        }
    }
}
