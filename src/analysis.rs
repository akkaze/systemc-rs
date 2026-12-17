//! TLM-1 analysis 端口与订阅者。

use std::cell::RefCell;
use std::ffi::{c_char, c_void};
use std::marker::PhantomData;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::NonNull;

use systemc_sys as ffi;

use crate::signal::SignalValue;
use crate::util::{cstring, non_null};

type AnalysisCallback<T> = Box<Box<dyn FnMut(T)>>;

/// 支持 analysis 传输的值类型。
pub trait AnalysisValue: SignalValue {
    #[doc(hidden)]
    unsafe fn analysis_port_create(name: *const c_char) -> *mut ffi::sysc_analysis_port;
    #[doc(hidden)]
    unsafe fn analysis_port_write(ptr: *mut ffi::sysc_analysis_port, value: Self);
    #[doc(hidden)]
    unsafe fn analysis_subscriber_create(
        callback: unsafe extern "C" fn(*mut c_void, Self),
        user: *mut c_void,
    ) -> *mut ffi::sysc_analysis_subscriber;
    #[doc(hidden)]
    unsafe fn analysis_bind(
        port: *mut ffi::sysc_analysis_port,
        subscriber: *mut ffi::sysc_analysis_subscriber,
    );
}

macro_rules! impl_analysis_value {
    ($ty:ty, $port_new:path, $port_write:path, $subscriber_new:path, $bind:path) => {
        impl AnalysisValue for $ty {
            unsafe fn analysis_port_create(name: *const c_char) -> *mut ffi::sysc_analysis_port {
                $port_new(name)
            }
            unsafe fn analysis_port_write(ptr: *mut ffi::sysc_analysis_port, value: Self) {
                $port_write(ptr, value)
            }
            unsafe fn analysis_subscriber_create(
                callback: unsafe extern "C" fn(*mut c_void, Self),
                user: *mut c_void,
            ) -> *mut ffi::sysc_analysis_subscriber {
                $subscriber_new(Some(callback), user)
            }
            unsafe fn analysis_bind(
                port: *mut ffi::sysc_analysis_port,
                subscriber: *mut ffi::sysc_analysis_subscriber,
            ) {
                $bind(port, subscriber)
            }
        }
    };
}

impl_analysis_value!(
    i32,
    ffi::sysc_analysis_int32_port_new,
    ffi::sysc_analysis_int32_port_write,
    ffi::sysc_analysis_int32_subscriber_new,
    ffi::sysc_analysis_int32_bind
);
impl_analysis_value!(
    u32,
    ffi::sysc_analysis_uint32_port_new,
    ffi::sysc_analysis_uint32_port_write,
    ffi::sysc_analysis_uint32_subscriber_new,
    ffi::sysc_analysis_uint32_bind
);
impl_analysis_value!(
    i64,
    ffi::sysc_analysis_int64_port_new,
    ffi::sysc_analysis_int64_port_write,
    ffi::sysc_analysis_int64_subscriber_new,
    ffi::sysc_analysis_int64_bind
);
impl_analysis_value!(
    u64,
    ffi::sysc_analysis_uint64_port_new,
    ffi::sysc_analysis_uint64_port_write,
    ffi::sysc_analysis_uint64_subscriber_new,
    ffi::sysc_analysis_uint64_bind
);
impl_analysis_value!(
    f32,
    ffi::sysc_analysis_float_port_new,
    ffi::sysc_analysis_float_port_write,
    ffi::sysc_analysis_float_subscriber_new,
    ffi::sysc_analysis_float_bind
);
impl_analysis_value!(
    f64,
    ffi::sysc_analysis_double_port_new,
    ffi::sysc_analysis_double_port_write,
    ffi::sysc_analysis_double_subscriber_new,
    ffi::sysc_analysis_double_bind
);

/// analysis 发布端（`tlm_analysis_port<T>`）。
pub struct AnalysisPort<T: AnalysisValue> {
    ptr: NonNull<ffi::sysc_analysis_port>,
    marker: PhantomData<T>,
}

impl<T: AnalysisValue> AnalysisPort<T> {
    pub fn new(name: &str) -> AnalysisPort<T> {
        let name = cstring(name);
        AnalysisPort {
            ptr: non_null(
                unsafe { T::analysis_port_create(name.as_ptr()) },
                "analysis port",
            ),
            marker: PhantomData,
        }
    }

    /// 向所有订阅者广播一个值。
    pub fn write(&self, value: T) {
        unsafe { T::analysis_port_write(self.ptr.as_ptr(), value) };
    }

    pub fn bind(&self, subscriber: &AnalysisSubscriber<T>) {
        unsafe { T::analysis_bind(self.ptr.as_ptr(), subscriber.ptr.as_ptr()) };
    }
}

/// analysis 订阅端，用 Rust 闭包实现 `tlm_analysis_if<T>::write`。
pub struct AnalysisSubscriber<T: AnalysisValue> {
    ptr: NonNull<ffi::sysc_analysis_subscriber>,
    _callbacks: RefCell<Vec<AnalysisCallback<T>>>,
    marker: PhantomData<T>,
}

impl<T: AnalysisValue> AnalysisSubscriber<T> {
    pub fn new<F>(callback: F) -> AnalysisSubscriber<T>
    where
        F: FnMut(T) + 'static,
    {
        let boxed: AnalysisCallback<T> = Box::new(Box::new(callback));
        let user = (&*boxed) as *const Box<dyn FnMut(T)> as *mut c_void;
        let ptr = non_null(
            unsafe { T::analysis_subscriber_create(analysis_trampoline::<T>, user) },
            "analysis subscriber",
        );
        AnalysisSubscriber {
            ptr,
            _callbacks: RefCell::new(vec![boxed]),
            marker: PhantomData,
        }
    }
}

unsafe extern "C" fn analysis_trampoline<T: AnalysisValue>(user: *mut c_void, value: T) {
    let callback = user as *mut Box<dyn FnMut(T)>;
    let result = catch_unwind(AssertUnwindSafe(|| (*(*callback))(value)));
    if result.is_err() {
        eprintln!("systemc-rs: analysis 回调发生 panic，已请求停止仿真");
        ffi::sysc_stop();
    }
}
