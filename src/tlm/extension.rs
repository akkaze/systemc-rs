//! Rust 类型到 shim 扩展容器 key 的映射，以及克隆/释放回调。

use std::any::TypeId;
use std::collections::HashMap;
use std::ffi::c_void;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Mutex, OnceLock};

use systemc_sys as ffi;

#[derive(Default)]
struct ExtensionTypes {
    keys: HashMap<TypeId, u32>,
}

fn extension_key<T: 'static>() -> u32 {
    static TYPES: OnceLock<Mutex<ExtensionTypes>> = OnceLock::new();
    let mut types = TYPES
        .get_or_init(|| Mutex::new(ExtensionTypes::default()))
        .lock()
        .unwrap();
    let next = types.keys.len() as u32;
    *types.keys.entry(TypeId::of::<T>()).or_insert(next)
}

pub(super) fn set<T: Clone + 'static>(payload: *mut ffi::sysc_tlm_payload, value: T) {
    let raw = Box::into_raw(Box::new(value)) as *mut c_void;
    let status = unsafe {
        ffi::sysc_tlm_payload_extension_set(
            payload,
            extension_key::<T>(),
            raw,
            Some(clone_value::<T>),
            Some(free_value::<T>),
        )
    };
    if status == 0 {
        unsafe { free_value::<T>(raw) };
        panic!("systemc-rs: 无法把扩展附加到 TLM 负载");
    }
}

pub(super) fn get<T: 'static>(payload: *const ffi::sysc_tlm_payload) -> *mut T {
    unsafe { ffi::sysc_tlm_payload_extension_get(payload, extension_key::<T>()) as *mut T }
}

pub(super) fn remove<T: 'static>(payload: *mut ffi::sysc_tlm_payload) -> bool {
    unsafe { ffi::sysc_tlm_payload_extension_remove(payload, extension_key::<T>()) != 0 }
}

unsafe extern "C" fn clone_value<T: Clone + 'static>(value: *const c_void) -> *mut c_void {
    let result = catch_unwind(AssertUnwindSafe(|| {
        let cloned = (*(value as *const T)).clone();
        Box::into_raw(Box::new(cloned)) as *mut c_void
    }));
    result.unwrap_or_else(|_| {
        eprintln!("systemc-rs: TLM 扩展克隆发生 panic，该扩展未复制");
        std::ptr::null_mut()
    })
}

unsafe extern "C" fn free_value<T: 'static>(value: *mut c_void) {
    let result = catch_unwind(AssertUnwindSafe(|| {
        drop(Box::from_raw(value as *mut T));
    }));
    if result.is_err() {
        eprintln!("systemc-rs: TLM 扩展析构发生 panic");
    }
}
