//! The `open` flags of Linux that the readers of files need to refuse a link and not to wait for a pipe. The standard library has no name for them
//! (`OpenOptionsExt::custom_flags` takes the number), and a name each module wrote for itself would be a copy that can differ.

/// Do not follow a link at the last name of the path (`ELOOP`, 40, when it is one). The value is different on the two architectures this program is built for.
#[cfg(target_arch = "x86_64")]
pub const O_NOFOLLOW: i32 = 0o400000;
#[cfg(target_arch = "aarch64")]
pub const O_NOFOLLOW: i32 = 0o100000;
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
compile_error!("the value of O_NOFOLLOW is not known for this architecture");

/// A pipe that was put in place of the file is not waited for: the open of a pipe with no writer returns at once.
pub const O_NONBLOCK: i32 = 0o4000;
