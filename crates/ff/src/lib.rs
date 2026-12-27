//! FFmpeg, as far as Outtake needs it, behind types that can't be used wrongly.
//! Times are microseconds from the start of a file.
#[allow(non_camel_case_types, non_snake_case, non_upper_case_globals, dead_code, clippy::all, unsafe_op_in_unsafe_fn, improper_ctypes)]
#[cfg_attr(windows, path = "sys_windows.rs")]
#[cfg_attr(not(windows), path = "sys_linux.rs")]
pub mod sys;
mod enc;
mod frame;
mod hw;
mod probe;
mod read;
mod sound;
mod still;

pub use enc::*;
pub use frame::*;
pub use hw::*;
pub use probe::*;
pub use read::*;
pub use sound::*;
pub use still::*;

use std::ffi::{CStr, CString, c_int};
use std::path::Path;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Error(pub String);
impl std::fmt::Display for Error { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(&self.0) } }
impl std::error::Error for Error {}
pub type Result<T> = std::result::Result<T, Error>;
pub(crate) fn err<T>(s: impl Into<String>) -> Result<T> { Err(Error(s.into())) }

pub(crate) const EOF: c_int = -(b'E' as c_int | (b'O' as c_int) << 8 | (b'F' as c_int) << 16 | (b' ' as c_int) << 24);
pub(crate) const AGAIN: c_int = -(libc::EAGAIN as c_int);
pub(crate) fn say(code: c_int) -> Error {
    let mut b = [0 as std::ffi::c_char; 256];
    unsafe { sys::av_strerror(code, b.as_mut_ptr(), b.len()); Error(CStr::from_ptr(b.as_ptr()).to_string_lossy().into_owned()) }
}
pub(crate) fn ok(code: c_int) -> Result<c_int> { if code < 0 { Err(say(code)) } else { Ok(code) } }
pub(crate) fn name(p: &Path) -> Result<CString> { CString::new(p.to_string_lossy().into_owned()).map_err(|_| Error("this name can't be used".into())) }
pub(crate) fn c(s: &str) -> CString { CString::new(s).unwrap_or_default() }
pub(crate) const NONE: i64 = i64::MIN;
pub(crate) const US: sys::AVRational = sys::AVRational { num: 1, den: 1_000_000 };

/// Tells FFmpeg to be quiet, or to say everything when OUTTAKE_LOG is set.
pub fn hush() { unsafe { sys::av_log_set_level(if std::env::var_os("OUTTAKE_LOG").is_some() { 40 } else { 8 }) } }
