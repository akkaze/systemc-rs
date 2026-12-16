//! VCD 波形追踪。

use std::ptr::NonNull;

use systemc_sys as ffi;

use crate::clock::Clock;
use crate::signal::{Signal, SignalValue};
use crate::util::{cstring, non_null};

/// VCD 追踪文件。
///
/// 文件在 `Drop` 时关闭并刷新到磁盘。
pub struct TraceFile {
    ptr: NonNull<ffi::sysc_trace_file>,
}

impl TraceFile {
    /// 创建 `<basename>.vcd`，时间精度为 1 fs。
    pub fn new(basename: &str) -> TraceFile {
        let name = cstring(basename);
        let ptr = unsafe { ffi::sysc_trace_file_new(name.as_ptr(), ffi::SYSC_FS) };
        TraceFile {
            ptr: non_null(ptr, "trace file"),
        }
    }

    /// 追踪一个信号。
    pub fn trace<T: SignalValue>(&self, signal: &Signal<T>, name: &str) {
        let name = cstring(name);
        unsafe { ffi::sysc_trace_signal(self.ptr.as_ptr(), signal.as_ptr(), name.as_ptr()) };
    }

    /// 追踪一个时钟。
    pub fn trace_clock(&self, clock: &Clock, name: &str) {
        let name = cstring(name);
        unsafe { ffi::sysc_trace_clock(self.ptr.as_ptr(), clock.as_ptr(), name.as_ptr()) };
    }
}

impl Drop for TraceFile {
    fn drop(&mut self) {
        unsafe { ffi::sysc_trace_file_close(self.ptr.as_ptr()) };
    }
}
