//! 进程句柄（`sc_process_handle`）与动态进程（`sc_spawn`）。

use std::ffi::{c_void, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::NonNull;

use systemc_sys as ffi;

use crate::util::{cstring, non_null};

/// SystemC 进程句柄。
pub struct Process {
    ptr: NonNull<ffi::sysc_process>,
    // 动态 spawn 时持有回调；静态进程句柄为 None。
    _callback: Option<Box<Box<dyn FnMut()>>>,
}

impl Process {
    /// 当前正在执行的进程。
    pub fn current() -> Process {
        Process {
            ptr: non_null(unsafe { ffi::sysc_current_process() }, "current process"),
            _callback: None,
        }
    }

    pub fn name(&self) -> String {
        unsafe { CStr::from_ptr(ffi::sysc_process_name(self.ptr.as_ptr())) }
            .to_string_lossy()
            .into_owned()
    }

    pub fn suspend(&self) {
        unsafe { ffi::sysc_process_suspend(self.ptr.as_ptr()) };
    }

    pub fn resume(&self) {
        unsafe { ffi::sysc_process_resume(self.ptr.as_ptr()) };
    }

    pub fn kill(&self) {
        unsafe { ffi::sysc_process_kill(self.ptr.as_ptr()) };
    }

    pub fn reset(&self) {
        unsafe { ffi::sysc_process_reset(self.ptr.as_ptr()) };
    }
}

/// 动态创建线程进程（对应 `sc_spawn`）。
///
/// 回调由返回的 [`Process`] 持有，保证进程运行期间闭包有效。
pub fn spawn_thread<F>(name: &str, body: F) -> Process
where
    F: FnMut() + 'static,
{
    let name = cstring(name);
    let callback: Box<Box<dyn FnMut()>> = Box::new(Box::new(body));
    let user = (&*callback) as *const Box<dyn FnMut()> as *mut c_void;
    let ptr = non_null(
        unsafe { ffi::sysc_spawn_thread(name.as_ptr(), Some(trampoline), user) },
        "spawned process",
    );
    // 所有权转移给 Process，避免闭包提前释放。
    Process {
        ptr,
        _callback: Some(callback),
    }
}

unsafe extern "C" fn trampoline(user: *mut c_void) {
    let callback = user as *mut Box<dyn FnMut()>;
    let result = catch_unwind(AssertUnwindSafe(|| (*(*callback))()));
    if result.is_err() {
        eprintln!("systemc-rs: 动态进程回调发生 panic，已请求停止仿真");
        ffi::sysc_stop();
    }
}
