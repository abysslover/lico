//! Random hexadecimal text read from the system source.

/// `2 * bytes` lower-case hex characters from `/dev/urandom`. Panics only if the system source cannot be opened or read (as it always did).
pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    #[cfg(windows)]
    lico_os::sys::random(&mut buf);
    #[cfg(not(windows))]
    std::fs::File::open("/dev/urandom").and_then(|mut f| std::io::Read::read_exact(&mut f, &mut buf)).expect("urandom");
    crate::hex::hex(&buf)
}
