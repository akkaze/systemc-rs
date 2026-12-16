//! SystemC 事件句柄。

use std::ffi::CStr;

use systemc_sys as ffi;

use crate::time::Time;
use crate::util::cstring;

/// 事件句柄，可安全复制。
///
/// 由 [`Event::new`] 创建的事件与信号内部的边沿事件共用同一类型。
/// 事件对象与仿真进程同生命周期，不提供显式释放。
#[derive(Clone, Copy)]
pub struct Event {
    pub(crate) ptr: *const ffi::sysc_event,
}

impl Event {
    /// 创建一个独立的用户事件。
    pub fn new(name: &str) -> Event {
        let name = cstring(name);
        Event {
            ptr: unsafe { ffi::sysc_event_new(name.as_ptr()) },
        }
    }

    /// 事件名。
    pub fn name(&self) -> String {
        unsafe { CStr::from_ptr(ffi::sysc_event_name(self.ptr)) }
            .to_string_lossy()
            .into_owned()
    }

    /// 立即通知事件（在当前 delta 周期内生效）。
    pub fn notify(&self) {
        unsafe { ffi::sysc_event_notify(self.ptr as *mut _) };
    }

    /// 在指定时间之后通知事件。
    pub fn notify_delayed(&self, time: Time) {
        let (value, unit) = time.to_ffi();
        unsafe { ffi::sysc_event_notify_delayed(self.ptr as *mut _, value, unit) };
    }

    /// 取消尚未生效的通知。
    pub fn cancel(&self) {
        unsafe { ffi::sysc_event_cancel(self.ptr as *mut _) };
    }

    pub(crate) fn as_ptr(&self) -> *const ffi::sysc_event {
        self.ptr
    }
}
