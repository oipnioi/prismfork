use std::panic::{catch_unwind, AssertUnwindSafe};

pub mod archive_path;
pub mod auth_parsers;
pub mod bedrock;
pub mod bedrock_pe;
pub mod commandline;
pub mod gradle;
pub mod gzip;
pub mod ini;
pub mod java_version;
pub mod log_parser;
pub mod logs;
pub mod mc_version_format;
pub mod meta_format;
pub mod modplatform_index;
pub mod murmur2;
pub mod qdcss;
pub mod rule;
pub mod string_utils;
pub mod updater;
pub mod version;

#[inline]
pub(crate) fn catch_ffi<F: FnOnce() -> bool>(f: F) -> bool {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(false)
}

#[repr(C)]
pub struct PfByteBuffer {
    pub ptr: *mut u8,
    pub len: usize,
    pub cap: usize,
}

impl PfByteBuffer {
    pub fn from_vec(mut v: Vec<u8>) -> Self {
        let ptr = v.as_mut_ptr();
        let len = v.len();
        let cap = v.capacity();
        std::mem::forget(v);
        Self { ptr, len, cap }
    }
}

#[no_mangle]
pub unsafe extern "C" fn pf_free_buffer(buf: PfByteBuffer) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !buf.ptr.is_null() && buf.cap > 0 {
            drop(Vec::from_raw_parts(buf.ptr, buf.len, buf.cap));
        }
    }));
}
