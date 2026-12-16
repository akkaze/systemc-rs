//! 字符串与 C 指针转换工具。

use std::ffi::CString;
use std::ptr::NonNull;

/// 把 Rust 字符串转成临时 C 字符串。
///
/// 若字符串内含 `\0` 则 panic：SystemC 的对象名不允许包含空字符。
pub(crate) fn cstring(value: &str) -> CString {
    CString::new(value).unwrap_or_else(|_| panic!("SystemC 名称中不能包含空字符：{value:?}"))
}

/// 组装非空裸指针数组，供 FFI 传入敏感列表。
pub(crate) fn event_ptrs(events: &[crate::event::Event]) -> Vec<*const systemc_sys::sysc_event> {
    events.iter().map(|event| event.as_ptr()).collect()
}

/// 把 FFI 返回的裸指针包装成 `NonNull`。
pub(crate) fn non_null<T>(ptr: *mut T, what: &str) -> NonNull<T> {
    NonNull::new(ptr).unwrap_or_else(|| panic!("SystemC 对象创建失败：{what}"))
}
