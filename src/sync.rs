//! 同步原语（`sc_mutex` / `sc_semaphore`）。

use std::ptr::NonNull;

use systemc_sys as ffi;

use crate::util::{cstring, non_null};

/// 互斥锁；`lock` / `unlock` 需在 `SC_THREAD` 中使用。
pub struct Mutex {
    ptr: NonNull<ffi::sysc_mutex>,
}

impl Mutex {
    pub fn new(name: &str) -> Mutex {
        let name = cstring(name);
        Mutex {
            ptr: non_null(unsafe { ffi::sysc_mutex_new(name.as_ptr()) }, "mutex"),
        }
    }

    pub fn lock(&self) {
        unsafe { ffi::sysc_mutex_lock(self.ptr.as_ptr()) };
    }

    pub fn unlock(&self) {
        unsafe { ffi::sysc_mutex_unlock(self.ptr.as_ptr()) };
    }

    pub fn trylock(&self) -> bool {
        unsafe { ffi::sysc_mutex_trylock(self.ptr.as_ptr()) != 0 }
    }
}

/// 计数信号量。
pub struct Semaphore {
    ptr: NonNull<ffi::sysc_semaphore>,
}

impl Semaphore {
    pub fn new(name: &str, initial: i32) -> Semaphore {
        let name = cstring(name);
        Semaphore {
            ptr: non_null(
                unsafe { ffi::sysc_semaphore_new(name.as_ptr(), initial) },
                "semaphore",
            ),
        }
    }

    pub fn wait(&self) {
        unsafe { ffi::sysc_semaphore_wait(self.ptr.as_ptr()) };
    }

    pub fn post(&self) {
        unsafe { ffi::sysc_semaphore_post(self.ptr.as_ptr()) };
    }

    pub fn trywait(&self) -> bool {
        unsafe { ffi::sysc_semaphore_trywait(self.ptr.as_ptr()) != 0 }
    }

    pub fn value(&self) -> i32 {
        unsafe { ffi::sysc_semaphore_get_value(self.ptr.as_ptr()) }
    }
}
