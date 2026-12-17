//! 模块与进程（`sc_module` / `SC_METHOD` / `SC_THREAD`）。

use std::cell::RefCell;
use std::ffi::{c_void, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::NonNull;

use systemc_sys as ffi;

use crate::event::Event;
use crate::util::{cstring, event_ptrs, non_null};

type ProcessCallback = Box<Box<dyn FnMut()>>;

/// SystemC 模块。
///
/// 一个模块可以注册多个方法进程或线程进程；所有进程必须在 `sc_start`
/// （即第一次推进仿真）之前注册完毕，这与 SystemC 的 elaboration 规则一致。
pub struct Module {
    ptr: NonNull<ffi::sysc_module>,
    // 回调所有权由 Rust 侧持有，保证进程运行时闭包仍然有效。
    callbacks: RefCell<Vec<ProcessCallback>>,
}

impl Module {
    /// 创建模块。
    pub fn new(name: &str) -> Module {
        let name = cstring(name);
        Module {
            ptr: non_null(
                unsafe { ffi::sysc_module_new(name.as_ptr()) },
                name.to_str().unwrap(),
            ),
            callbacks: RefCell::new(Vec::new()),
        }
    }

    /// 模块名。
    pub fn name(&self) -> String {
        unsafe { CStr::from_ptr(ffi::sysc_module_name(self.ptr.as_ptr())) }
            .to_string_lossy()
            .into_owned()
    }

    /// 注册方法进程（对应 `SC_METHOD`）。
    ///
    /// `sensitivity` 中的任一事件触发时调用 `body`；
    /// `dont_initialize = true` 表示仿真开始时不再额外执行一次。
    pub fn method<F>(&self, name: &str, sensitivity: &[Event], dont_initialize: bool, body: F)
    where
        F: FnMut() + 'static,
    {
        let name = cstring(name);
        let events = event_ptrs(sensitivity);
        let user = self.store_callback(body);
        unsafe {
            ffi::sysc_module_add_method(
                self.ptr.as_ptr(),
                name.as_ptr(),
                Some(trampoline),
                user,
                i32::from(dont_initialize),
                events.as_ptr(),
                events.len(),
            );
        }
    }

    /// 注册线程进程（对应 `SC_THREAD`）。
    ///
    /// `body` 内可以调用 [`crate::wait`] 系列函数；
    /// SystemC 会在 `body` 首次返回时结束该线程。
    pub fn thread<F>(&self, name: &str, sensitivity: &[Event], body: F)
    where
        F: FnMut() + 'static,
    {
        let name = cstring(name);
        let events = event_ptrs(sensitivity);
        let user = self.store_callback(body);
        unsafe {
            ffi::sysc_module_add_thread(
                self.ptr.as_ptr(),
                name.as_ptr(),
                Some(trampoline),
                user,
                events.as_ptr(),
                events.len(),
            );
        }
    }

    /// 把闭包装箱并返回传给 C++ 的薄指针。
    fn store_callback<F>(&self, body: F) -> *mut c_void
    where
        F: FnMut() + 'static,
    {
        let boxed: ProcessCallback = Box::new(Box::new(body));
        let user = (&*boxed) as *const Box<dyn FnMut()> as *mut c_void;
        self.callbacks.borrow_mut().push(boxed);
        user
    }
}

/// C++ 进程回调入口。
///
/// panic 不能穿过 C++ 栈帧，因此这里捕获 panic 并停止仿真。
unsafe extern "C" fn trampoline(user: *mut c_void) {
    let callback = user as *mut Box<dyn FnMut()>;
    let result = catch_unwind(AssertUnwindSafe(|| (*(*callback))()));
    if result.is_err() {
        eprintln!("systemc-rs: 进程回调发生 panic，已请求停止仿真");
        ffi::sysc_stop();
    }
}
