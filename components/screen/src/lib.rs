//! `lico-screen`: screen capture, X11 clipboard, pasted picture slots, virtual Xvfb displays, and xjob dispatch.

pub mod capture;
pub mod clipboard;
pub mod fit;
pub mod pasted;
#[cfg(test)]
mod test_support;
#[cfg(any(test, feature = "testing"))]
mod testgate;
pub mod vdisplay;
pub mod xjob;
