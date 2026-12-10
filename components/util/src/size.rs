//! The size text of a number of bytes.

/// `4 B`, `4.0 KiB`, `1.5 MiB`: a tenth of a unit, rounded half up, in whole numbers.
pub fn size_text(bytes: usize) -> String {
    let tenths = |unit: usize| (bytes * 10 + unit / 2) / unit;
    if bytes < 1024 {
        format!("{bytes} B")
    } else if tenths(1024) < 10_240 {
        format!("{}.{} KiB", tenths(1024) / 10, tenths(1024) % 10)
    } else {
        format!("{}.{} MiB", tenths(1 << 20) / 10, tenths(1 << 20) % 10)
    }
}
