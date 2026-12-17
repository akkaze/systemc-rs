//! 类型化信号（`sc_signal<T>`）。

use std::ffi::c_char;
use std::marker::PhantomData;
use std::ptr::NonNull;

use systemc_sys as ffi;

use crate::event::Event;
use crate::interop::BindStatus;
use crate::util::cstring;

/// 可以作为 SystemC 信号值使用的类型。
pub trait SignalValue: Copy + 'static {
    /// SystemC 信号的初始值。
    const DEFAULT: Self;

    #[doc(hidden)]
    unsafe fn create(name: *const c_char, initial: Self) -> *mut ffi::sysc_signal;
    #[doc(hidden)]
    unsafe fn read_raw(ptr: *const ffi::sysc_signal) -> Self;
    #[doc(hidden)]
    unsafe fn write_raw(ptr: *mut ffi::sysc_signal, value: Self);
    #[doc(hidden)]
    unsafe fn bind_external_port(
        ptr: *mut ffi::sysc_signal,
        path: *const c_char,
    ) -> ffi::sysc_bind_status;
}

macro_rules! impl_signal_value {
    ($type:ty, $default:expr, $new:path, $read:path, $write:path, $bind_external:path) => {
        impl SignalValue for $type {
            const DEFAULT: Self = $default;

            unsafe fn create(name: *const c_char, initial: Self) -> *mut ffi::sysc_signal {
                $new(name, initial)
            }

            unsafe fn read_raw(ptr: *const ffi::sysc_signal) -> Self {
                $read(ptr)
            }

            unsafe fn write_raw(ptr: *mut ffi::sysc_signal, value: Self) {
                $write(ptr, value)
            }

            unsafe fn bind_external_port(
                ptr: *mut ffi::sysc_signal,
                path: *const c_char,
            ) -> ffi::sysc_bind_status {
                $bind_external(ptr, path)
            }
        }
    };
}

impl SignalValue for bool {
    const DEFAULT: Self = false;

    unsafe fn create(name: *const c_char, initial: Self) -> *mut ffi::sysc_signal {
        ffi::sysc_signal_bool_new(name, i32::from(initial))
    }

    unsafe fn read_raw(ptr: *const ffi::sysc_signal) -> Self {
        ffi::sysc_signal_bool_read(ptr) != 0
    }

    unsafe fn write_raw(ptr: *mut ffi::sysc_signal, value: Self) {
        ffi::sysc_signal_bool_write(ptr, i32::from(value))
    }

    unsafe fn bind_external_port(
        ptr: *mut ffi::sysc_signal,
        path: *const c_char,
    ) -> ffi::sysc_bind_status {
        ffi::sysc_signal_bool_bind_external_port(ptr, path)
    }
}

impl_signal_value!(
    i32,
    0,
    ffi::sysc_signal_int32_new,
    ffi::sysc_signal_int32_read,
    ffi::sysc_signal_int32_write,
    ffi::sysc_signal_int32_bind_external_port
);
impl_signal_value!(
    u32,
    0,
    ffi::sysc_signal_uint32_new,
    ffi::sysc_signal_uint32_read,
    ffi::sysc_signal_uint32_write,
    ffi::sysc_signal_uint32_bind_external_port
);
impl_signal_value!(
    i64,
    0,
    ffi::sysc_signal_int64_new,
    ffi::sysc_signal_int64_read,
    ffi::sysc_signal_int64_write,
    ffi::sysc_signal_int64_bind_external_port
);
impl_signal_value!(
    u64,
    0,
    ffi::sysc_signal_uint64_new,
    ffi::sysc_signal_uint64_read,
    ffi::sysc_signal_uint64_write,
    ffi::sysc_signal_uint64_bind_external_port
);
impl_signal_value!(
    f32,
    0.0,
    ffi::sysc_signal_float_new,
    ffi::sysc_signal_float_read,
    ffi::sysc_signal_float_write,
    ffi::sysc_signal_float_bind_external_port
);
impl_signal_value!(
    f64,
    0.0,
    ffi::sysc_signal_double_new,
    ffi::sysc_signal_double_read,
    ffi::sysc_signal_double_write,
    ffi::sysc_signal_double_bind_external_port
);

/// SystemC 信号（对应 `sc_signal<T>`）。
///
/// `Signal` 是共享句柄：克隆得到的是同一个底层信号，可在多个进程回调中读写。
pub struct Signal<T: SignalValue> {
    ptr: NonNull<ffi::sysc_signal>,
    marker: PhantomData<T>,
}

impl<T: SignalValue> Signal<T> {
    /// 用默认初始值创建信号。
    pub fn new(name: &str) -> Signal<T> {
        Self::with_initial(name, T::DEFAULT)
    }

    /// 用指定初始值创建信号。
    pub fn with_initial(name: &str, initial: T) -> Signal<T> {
        let name = cstring(name);
        let ptr = unsafe { T::create(name.as_ptr(), initial) };
        Signal {
            ptr: NonNull::new(ptr).expect("SystemC 信号创建失败"),
            marker: PhantomData,
        }
    }

    /// 读取当前值。
    pub fn read(&self) -> T {
        unsafe { T::read_raw(self.ptr.as_ptr()) }
    }

    /// 写入新值（在下一个 delta 周期生效）。
    pub fn write(&self, value: T) {
        unsafe { T::write_raw(self.ptr.as_ptr(), value) }
    }

    /// 值变化事件。
    pub fn value_changed_event(&self) -> Event {
        Event {
            ptr: unsafe { ffi::sysc_signal_value_changed_event(self.ptr.as_ptr()) },
        }
    }

    /// 把本信号接到 C++ 模块的端口上（`sc_in` / `sc_out` / `sc_inout`）。
    ///
    /// `path` 是 C++ 侧端口的完整层次名，例如 `"cpp_mem.value"`。
    /// 必须在第一次推进仿真之前调用。
    pub fn bind_external_port(&self, path: &str) -> BindStatus {
        let path = cstring(path);
        let raw = unsafe { T::bind_external_port(self.ptr.as_ptr(), path.as_ptr()) };
        BindStatus::from_raw(raw)
    }

    pub(crate) fn as_ptr(&self) -> *const ffi::sysc_signal {
        self.ptr.as_ptr()
    }
}

impl<T: SignalValue> Clone for Signal<T> {
    fn clone(&self) -> Signal<T> {
        Signal {
            ptr: self.ptr,
            marker: PhantomData,
        }
    }
}

impl Signal<bool> {
    /// 上升沿事件。
    pub fn posedge_event(&self) -> Event {
        Event {
            ptr: unsafe { ffi::sysc_signal_posedge_event(self.ptr.as_ptr()) },
        }
    }

    /// 下降沿事件。
    pub fn negedge_event(&self) -> Event {
        Event {
            ptr: unsafe { ffi::sysc_signal_negedge_event(self.ptr.as_ptr()) },
        }
    }
}
