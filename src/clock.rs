//! 时钟（`sc_clock`）。

use std::ptr::NonNull;

use systemc_sys as ffi;

use crate::event::Event;
use crate::interop::BindStatus;
use crate::time::Time;
use crate::util::{cstring, non_null};

/// SystemC 时钟，本质上是一个周期性翻转的 `bool` 信号。
pub struct Clock {
    ptr: NonNull<ffi::sysc_clock>,
}

impl Clock {
    /// 创建占空比 50%、从 0 时刻起以正半周期开始的时钟。
    pub fn new(name: &str, period: Time) -> Clock {
        Clock::with_options(name, period, 0.5, Time::ZERO, true)
    }

    /// 创建自定义时钟。
    ///
    /// * `duty_cycle` —— 高电平占一个周期的比例；
    /// * `start_time` —— 时钟开始翻转前的延迟；
    /// * `posedge_first` —— 是否先进入高电平。
    pub fn with_options(
        name: &str,
        period: Time,
        duty_cycle: f64,
        start_time: Time,
        posedge_first: bool,
    ) -> Clock {
        let name = cstring(name);
        let (period_value, period_unit) = period.to_ffi();
        let (start_value, start_unit) = start_time.to_ffi();
        let ptr = unsafe {
            ffi::sysc_clock_new(
                name.as_ptr(),
                period_value,
                period_unit,
                duty_cycle,
                start_value,
                start_unit,
                i32::from(posedge_first),
            )
        };
        Clock {
            ptr: non_null(ptr, "clock"),
        }
    }

    /// 当前时钟值。
    pub fn read(&self) -> bool {
        unsafe { ffi::sysc_clock_read(self.ptr.as_ptr()) != 0 }
    }

    /// 时钟周期。
    pub fn period(&self) -> Time {
        Time::from_seconds(unsafe { ffi::sysc_clock_period_seconds(self.ptr.as_ptr()) })
    }

    /// 把时钟接到 C++ 模块的布尔输入端口上，`path` 形如 `"cpp_mem.clk"`。
    ///
    /// 必须在第一次推进仿真之前调用。
    pub fn bind_external_port(&self, path: &str) -> BindStatus {
        let path = cstring(path);
        let raw = unsafe { ffi::sysc_clock_bind_external_port(self.ptr.as_ptr(), path.as_ptr()) };
        BindStatus::from_raw(raw)
    }

    /// 上升沿事件。
    pub fn posedge_event(&self) -> Event {
        Event {
            ptr: unsafe { ffi::sysc_clock_posedge_event(self.ptr.as_ptr()) },
        }
    }

    /// 下降沿事件。
    pub fn negedge_event(&self) -> Event {
        Event {
            ptr: unsafe { ffi::sysc_clock_negedge_event(self.ptr.as_ptr()) },
        }
    }

    pub(crate) fn as_ptr(&self) -> *const ffi::sysc_clock {
        self.ptr.as_ptr()
    }
}
