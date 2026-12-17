//! 端口（`sc_in` / `sc_out` / `sc_inout`）与 FIFO（`sc_fifo` / `tlm_fifo`）。

use std::ffi::{c_char, c_int};
use std::marker::PhantomData;
use std::ptr::NonNull;

use systemc_sys as ffi;

use crate::event::Event;
use crate::interop::BindStatus;
use crate::signal::{Signal, SignalValue};
use crate::util::{cstring, non_null};

/// 支持端口与 FIFO 的值类型。
pub trait ChannelValue: SignalValue {
    #[doc(hidden)]
    unsafe fn port_create(name: *const c_char, dir: ffi::sysc_port_dir) -> *mut ffi::sysc_port;
    #[doc(hidden)]
    unsafe fn port_read(ptr: *const ffi::sysc_port) -> Self;
    #[doc(hidden)]
    unsafe fn port_write(ptr: *mut ffi::sysc_port, value: Self);
    #[doc(hidden)]
    unsafe fn port_bind(ptr: *mut ffi::sysc_port, signal: *mut ffi::sysc_signal);
    #[doc(hidden)]
    unsafe fn port_bind_external(
        ptr: *mut ffi::sysc_port,
        path: *const c_char,
    ) -> ffi::sysc_bind_status;

    #[doc(hidden)]
    unsafe fn fifo_create(name: *const c_char, size: c_int) -> *mut ffi::sysc_fifo;
    #[doc(hidden)]
    unsafe fn fifo_read(ptr: *mut ffi::sysc_fifo) -> Self;
    #[doc(hidden)]
    unsafe fn fifo_write(ptr: *mut ffi::sysc_fifo, value: Self);
    #[doc(hidden)]
    unsafe fn fifo_nb_read(ptr: *mut ffi::sysc_fifo, value: *mut Self) -> bool;
    #[doc(hidden)]
    unsafe fn fifo_nb_write(ptr: *mut ffi::sysc_fifo, value: Self) -> bool;
    #[doc(hidden)]
    unsafe fn fifo_peek(ptr: *mut ffi::sysc_fifo) -> Self;
    #[doc(hidden)]
    unsafe fn fifo_nb_peek(ptr: *mut ffi::sysc_fifo, value: *mut Self) -> bool;
}

macro_rules! impl_channel_value {
    ($ty:ty, $port_new:path, $port_read:path, $port_write:path, $port_bind:path,
     $port_bind_external:path,
     $fifo_new:path, $fifo_read:path, $fifo_write:path, $fifo_nb_read:path,
     $fifo_nb_write:path, $fifo_peek:path, $fifo_nb_peek:path) => {
        impl ChannelValue for $ty {
            unsafe fn port_create(
                name: *const c_char,
                dir: ffi::sysc_port_dir,
            ) -> *mut ffi::sysc_port {
                $port_new(name, dir)
            }
            unsafe fn port_read(ptr: *const ffi::sysc_port) -> Self {
                $port_read(ptr)
            }
            unsafe fn port_write(ptr: *mut ffi::sysc_port, value: Self) {
                $port_write(ptr, value)
            }
            unsafe fn port_bind(ptr: *mut ffi::sysc_port, signal: *mut ffi::sysc_signal) {
                $port_bind(ptr, signal)
            }
            unsafe fn port_bind_external(
                ptr: *mut ffi::sysc_port,
                path: *const c_char,
            ) -> ffi::sysc_bind_status {
                $port_bind_external(ptr, path)
            }

            unsafe fn fifo_create(name: *const c_char, size: c_int) -> *mut ffi::sysc_fifo {
                $fifo_new(name, size)
            }
            unsafe fn fifo_read(ptr: *mut ffi::sysc_fifo) -> Self {
                $fifo_read(ptr)
            }
            unsafe fn fifo_write(ptr: *mut ffi::sysc_fifo, value: Self) {
                $fifo_write(ptr, value)
            }
            unsafe fn fifo_nb_read(ptr: *mut ffi::sysc_fifo, value: *mut Self) -> bool {
                $fifo_nb_read(ptr, value) != 0
            }
            unsafe fn fifo_nb_write(ptr: *mut ffi::sysc_fifo, value: Self) -> bool {
                $fifo_nb_write(ptr, value) != 0
            }
            unsafe fn fifo_peek(ptr: *mut ffi::sysc_fifo) -> Self {
                let mut value = Self::DEFAULT;
                $fifo_peek(ptr, &mut value);
                value
            }
            unsafe fn fifo_nb_peek(ptr: *mut ffi::sysc_fifo, value: *mut Self) -> bool {
                $fifo_nb_peek(ptr, value) != 0
            }
        }
    };
}

impl_channel_value!(
    i32,
    ffi::sysc_port_int32_new,
    ffi::sysc_port_int32_read,
    ffi::sysc_port_int32_write,
    ffi::sysc_port_int32_bind,
    ffi::sysc_port_int32_bind_external_signal,
    ffi::sysc_fifo_int32_new,
    ffi::sysc_fifo_int32_read,
    ffi::sysc_fifo_int32_write,
    ffi::sysc_fifo_int32_nb_read,
    ffi::sysc_fifo_int32_nb_write,
    ffi::sysc_fifo_int32_peek,
    ffi::sysc_fifo_int32_nb_peek
);
impl_channel_value!(
    u32,
    ffi::sysc_port_uint32_new,
    ffi::sysc_port_uint32_read,
    ffi::sysc_port_uint32_write,
    ffi::sysc_port_uint32_bind,
    ffi::sysc_port_uint32_bind_external_signal,
    ffi::sysc_fifo_uint32_new,
    ffi::sysc_fifo_uint32_read,
    ffi::sysc_fifo_uint32_write,
    ffi::sysc_fifo_uint32_nb_read,
    ffi::sysc_fifo_uint32_nb_write,
    ffi::sysc_fifo_uint32_peek,
    ffi::sysc_fifo_uint32_nb_peek
);
impl_channel_value!(
    i64,
    ffi::sysc_port_int64_new,
    ffi::sysc_port_int64_read,
    ffi::sysc_port_int64_write,
    ffi::sysc_port_int64_bind,
    ffi::sysc_port_int64_bind_external_signal,
    ffi::sysc_fifo_int64_new,
    ffi::sysc_fifo_int64_read,
    ffi::sysc_fifo_int64_write,
    ffi::sysc_fifo_int64_nb_read,
    ffi::sysc_fifo_int64_nb_write,
    ffi::sysc_fifo_int64_peek,
    ffi::sysc_fifo_int64_nb_peek
);
impl_channel_value!(
    u64,
    ffi::sysc_port_uint64_new,
    ffi::sysc_port_uint64_read,
    ffi::sysc_port_uint64_write,
    ffi::sysc_port_uint64_bind,
    ffi::sysc_port_uint64_bind_external_signal,
    ffi::sysc_fifo_uint64_new,
    ffi::sysc_fifo_uint64_read,
    ffi::sysc_fifo_uint64_write,
    ffi::sysc_fifo_uint64_nb_read,
    ffi::sysc_fifo_uint64_nb_write,
    ffi::sysc_fifo_uint64_peek,
    ffi::sysc_fifo_uint64_nb_peek
);
impl_channel_value!(
    f32,
    ffi::sysc_port_float_new,
    ffi::sysc_port_float_read,
    ffi::sysc_port_float_write,
    ffi::sysc_port_float_bind,
    ffi::sysc_port_float_bind_external_signal,
    ffi::sysc_fifo_float_new,
    ffi::sysc_fifo_float_read,
    ffi::sysc_fifo_float_write,
    ffi::sysc_fifo_float_nb_read,
    ffi::sysc_fifo_float_nb_write,
    ffi::sysc_fifo_float_peek,
    ffi::sysc_fifo_float_nb_peek
);
impl_channel_value!(
    f64,
    ffi::sysc_port_double_new,
    ffi::sysc_port_double_read,
    ffi::sysc_port_double_write,
    ffi::sysc_port_double_bind,
    ffi::sysc_port_double_bind_external_signal,
    ffi::sysc_fifo_double_new,
    ffi::sysc_fifo_double_read,
    ffi::sysc_fifo_double_write,
    ffi::sysc_fifo_double_nb_read,
    ffi::sysc_fifo_double_nb_write,
    ffi::sysc_fifo_double_peek,
    ffi::sysc_fifo_double_nb_peek
);

impl ChannelValue for bool {
    unsafe fn port_create(name: *const c_char, dir: ffi::sysc_port_dir) -> *mut ffi::sysc_port {
        ffi::sysc_port_bool_new(name, dir)
    }
    unsafe fn port_read(ptr: *const ffi::sysc_port) -> Self {
        ffi::sysc_port_bool_read(ptr) != 0
    }
    unsafe fn port_write(ptr: *mut ffi::sysc_port, value: Self) {
        ffi::sysc_port_bool_write(ptr, i32::from(value))
    }
    unsafe fn port_bind(ptr: *mut ffi::sysc_port, signal: *mut ffi::sysc_signal) {
        ffi::sysc_port_bool_bind(ptr, signal)
    }
    unsafe fn port_bind_external(
        ptr: *mut ffi::sysc_port,
        path: *const c_char,
    ) -> ffi::sysc_bind_status {
        ffi::sysc_port_bool_bind_external_signal(ptr, path)
    }

    unsafe fn fifo_create(name: *const c_char, size: c_int) -> *mut ffi::sysc_fifo {
        ffi::sysc_fifo_bool_new(name, size)
    }
    unsafe fn fifo_read(ptr: *mut ffi::sysc_fifo) -> Self {
        ffi::sysc_fifo_bool_read(ptr) != 0
    }
    unsafe fn fifo_write(ptr: *mut ffi::sysc_fifo, value: Self) {
        ffi::sysc_fifo_bool_write(ptr, i32::from(value))
    }
    unsafe fn fifo_nb_read(ptr: *mut ffi::sysc_fifo, value: *mut Self) -> bool {
        let mut raw = 0;
        if ffi::sysc_fifo_bool_nb_read(ptr, &mut raw) == 0 {
            return false;
        }
        *value = raw != 0;
        true
    }
    unsafe fn fifo_nb_write(ptr: *mut ffi::sysc_fifo, value: Self) -> bool {
        ffi::sysc_fifo_bool_nb_write(ptr, i32::from(value)) != 0
    }
    unsafe fn fifo_peek(ptr: *mut ffi::sysc_fifo) -> Self {
        let mut raw = 0;
        ffi::sysc_fifo_bool_peek(ptr, &mut raw);
        raw != 0
    }
    unsafe fn fifo_nb_peek(ptr: *mut ffi::sysc_fifo, value: *mut Self) -> bool {
        let mut raw = 0;
        if ffi::sysc_fifo_bool_nb_peek(ptr, &mut raw) == 0 {
            return false;
        }
        *value = raw != 0;
        true
    }
}

/// 端口方向。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PortDirection {
    Input,
    Output,
    InOut,
}

impl PortDirection {
    fn to_raw(self) -> ffi::sysc_port_dir {
        match self {
            PortDirection::Input => ffi::sysc_port_dir::SYSC_PORT_IN,
            PortDirection::Output => ffi::sysc_port_dir::SYSC_PORT_OUT,
            PortDirection::InOut => ffi::sysc_port_dir::SYSC_PORT_INOUT,
        }
    }
}

/// SystemC 端口（`sc_in<T>` / `sc_out<T>` / `sc_inout<T>`）。
pub struct Port<T: ChannelValue> {
    ptr: NonNull<ffi::sysc_port>,
    marker: PhantomData<T>,
}

impl<T: ChannelValue> Port<T> {
    pub fn new(name: &str, direction: PortDirection) -> Port<T> {
        let name = cstring(name);
        Port {
            ptr: non_null(
                unsafe { T::port_create(name.as_ptr(), direction.to_raw()) },
                "port",
            ),
            marker: PhantomData,
        }
    }

    pub fn input(name: &str) -> Port<T> {
        Self::new(name, PortDirection::Input)
    }

    pub fn output(name: &str) -> Port<T> {
        Self::new(name, PortDirection::Output)
    }

    pub fn inout(name: &str) -> Port<T> {
        Self::new(name, PortDirection::InOut)
    }

    /// 绑定到信号，必须在第一次推进仿真之前调用。
    pub fn bind(&self, signal: &Signal<T>) {
        unsafe { T::port_bind(self.ptr.as_ptr(), signal.as_ptr() as *mut _) };
    }

    /// 绑定到 C++ 模块内部的信号，`path` 形如 `"cpp_mem.bus"`。
    ///
    /// 必须在第一次推进仿真之前调用。
    pub fn bind_external_signal(&self, path: &str) -> BindStatus {
        let path = cstring(path);
        let raw = unsafe { T::port_bind_external(self.ptr.as_ptr(), path.as_ptr()) };
        BindStatus::from_raw(raw)
    }

    pub fn read(&self) -> T {
        unsafe { T::port_read(self.ptr.as_ptr()) }
    }

    /// 写端口（仅 `Output` / `InOut` 有意义）。
    pub fn write(&self, value: T) {
        unsafe { T::port_write(self.ptr.as_ptr(), value) };
    }

    /// 默认事件（所绑定信号的值变化事件）。
    pub fn default_event(&self) -> Event {
        Event {
            ptr: unsafe { ffi::sysc_port_default_event(self.ptr.as_ptr()) },
        }
    }
}

/// 阻塞 FIFO，底层为 `tlm_fifo`（同时满足 `sc_fifo` 与 TLM-1 语义）。
pub struct Fifo<T: ChannelValue> {
    ptr: NonNull<ffi::sysc_fifo>,
    marker: PhantomData<T>,
}

/// 克隆只复制句柄，底层仍是同一个 SystemC FIFO。
impl<T: ChannelValue> Clone for Fifo<T> {
    fn clone(&self) -> Fifo<T> {
        Fifo {
            ptr: self.ptr,
            marker: PhantomData,
        }
    }
}

impl<T: ChannelValue> Fifo<T> {
    /// `size` 为容量；传负数表示无界 FIFO。
    pub fn new(name: &str, size: i32) -> Fifo<T> {
        let name = cstring(name);
        Fifo {
            ptr: non_null(unsafe { T::fifo_create(name.as_ptr(), size) }, "fifo"),
            marker: PhantomData,
        }
    }

    /// 阻塞读取（只能在 `SC_THREAD` 中调用）。
    pub fn read(&self) -> T {
        unsafe { T::fifo_read(self.ptr.as_ptr()) }
    }

    /// 阻塞写入（只能在 `SC_THREAD` 中调用）。
    pub fn write(&self, value: T) {
        unsafe { T::fifo_write(self.ptr.as_ptr(), value) };
    }

    pub fn nb_read(&self) -> Option<T> {
        let mut value = T::DEFAULT;
        if unsafe { T::fifo_nb_read(self.ptr.as_ptr(), &mut value) } {
            Some(value)
        } else {
            None
        }
    }

    pub fn nb_write(&self, value: T) -> bool {
        unsafe { T::fifo_nb_write(self.ptr.as_ptr(), value) }
    }

    /// 阻塞窥探队首但不移除。
    pub fn peek(&self) -> T {
        unsafe { T::fifo_peek(self.ptr.as_ptr()) }
    }

    pub fn nb_peek(&self) -> Option<T> {
        let mut value = T::DEFAULT;
        if unsafe { T::fifo_nb_peek(self.ptr.as_ptr(), &mut value) } {
            Some(value)
        } else {
            None
        }
    }

    pub fn num_available(&self) -> i32 {
        unsafe { ffi::sysc_fifo_num_available(self.ptr.as_ptr()) }
    }

    /// 剩余容量；无界 FIFO 返回 -1。
    pub fn num_free(&self) -> i32 {
        unsafe { ffi::sysc_fifo_num_free(self.ptr.as_ptr()) }
    }
}
