//! 仿真控制与线程等待函数。

use std::ffi::CStr;

use systemc_sys as ffi;

use crate::event::Event;
use crate::time::Time;

/// SystemC 仿真内核入口。
///
/// 内核状态是进程级全局的：同一进程内只能进行一次完整仿真，
/// 因此 `Simulator` 没有实例状态，全部以关联函数调用。
pub struct Simulator;

impl Simulator {
    /// 设置全局时间精度（必须在任何 `sc_time` 创建之前调用）。
    pub fn set_time_resolution(resolution: Time) {
        let (value, unit) = resolution.to_ffi();
        unsafe { ffi::sysc_set_time_resolution(value, unit) };
    }

    /// 当前全局时间精度。
    pub fn time_resolution() -> Time {
        Time::from_seconds(unsafe { ffi::sysc_time_resolution_seconds() })
    }

    /// 推进仿真指定时长。
    pub fn run(duration: Time) {
        let (value, unit) = duration.to_ffi();
        unsafe { ffi::sysc_start(value, unit) };
    }

    /// 只推进一个 delta 周期。
    pub fn run_delta() {
        unsafe { ffi::sysc_start_delta() };
    }

    /// 请求结束仿真。
    pub fn stop() {
        unsafe { ffi::sysc_stop() };
    }

    /// 暂停仿真（可再次调用 [`Simulator::run`] 继续）。
    pub fn pause() {
        unsafe { ffi::sysc_pause() };
    }

    /// 仿真内核是否正在运行。
    pub fn is_running() -> bool {
        unsafe { ffi::sysc_is_running() != 0 }
    }

    /// 当前仿真时间。
    pub fn now() -> Time {
        Time::from_seconds(unsafe { ffi::sysc_now(ffi::SYSC_SEC) })
    }

    /// 当前时刻累计的 delta 周期数。
    pub fn delta_count() -> u64 {
        unsafe { ffi::sysc_delta_count() }
    }

    /// 当前时间的 SystemC 文本表示，例如 `10 ns`。
    pub fn time_stamp() -> String {
        let raw = unsafe { ffi::sysc_time_stamp_string() };
        let text = unsafe { CStr::from_ptr(raw) }
            .to_string_lossy()
            .into_owned();
        unsafe { ffi::sysc_string_free(raw) };
        text
    }

    /// SystemC 库版本。
    pub fn version() -> String {
        unsafe { CStr::from_ptr(ffi::sysc_version()) }
            .to_string_lossy()
            .into_owned()
    }
}

/// 当前线程进程等待指定时长。
///
/// 只能在 [`crate::Module::thread`] 注册的回调内调用。
pub fn wait(time: Time) {
    let (value, unit) = time.to_ffi();
    unsafe { ffi::sysc_wait_time(value, unit) };
}

/// 等待事件触发。
///
/// 只能在 [`crate::Module::thread`] 注册的回调内调用。
pub fn wait_event(event: Event) {
    unsafe { ffi::sysc_wait_event(event.as_ptr()) };
}

/// 等待事件触发或超时；返回事件是否被触发。
///
/// 只能在 [`crate::Module::thread`] 注册的回调内调用。
pub fn wait_timeout(event: Event, timeout: Time) -> bool {
    let (value, unit) = timeout.to_ffi();
    unsafe { ffi::sysc_wait_timeout(event.as_ptr(), value, unit) != 0 }
}

/// 等待若干 delta 周期。
///
/// 只能在 [`crate::Module::thread`] 注册的回调内调用。
pub fn wait_delta(cycles: u32) {
    unsafe { ffi::sysc_wait_delta(cycles as i32) };
}

/// 等待列表中的所有事件都触发（`sc_event_and_list`）。
pub fn wait_all(events: &[Event]) {
    let ptrs: Vec<_> = events.iter().map(|event| event.as_ptr()).collect();
    unsafe { ffi::sysc_wait_all(ptrs.as_ptr(), ptrs.len()) };
}

/// 等待列表中的任一事件触发（`sc_event_or_list`）。
pub fn wait_any(events: &[Event]) {
    let ptrs: Vec<_> = events.iter().map(|event| event.as_ptr()).collect();
    unsafe { ffi::sysc_wait_any(ptrs.as_ptr(), ptrs.len()) };
}

/// 等待所有事件或超时。
pub fn wait_all_timeout(events: &[Event], timeout: Time) {
    let ptrs: Vec<_> = events.iter().map(|event| event.as_ptr()).collect();
    let (value, unit) = timeout.to_ffi();
    unsafe { ffi::sysc_wait_all_timeout(ptrs.as_ptr(), ptrs.len(), value, unit) };
}

/// 等待任一事件或超时。
pub fn wait_any_timeout(events: &[Event], timeout: Time) {
    let ptrs: Vec<_> = events.iter().map(|event| event.as_ptr()).collect();
    let (value, unit) = timeout.to_ffi();
    unsafe { ffi::sysc_wait_any_timeout(ptrs.as_ptr(), ptrs.len(), value, unit) };
}
