//! 层次结构查询（`sc_object`）与报告（`sc_report`）。

use std::ffi::CStr;

use systemc_sys as ffi;

use crate::util::cstring;

/// SystemC 对象（模块、信号、端口、进程等）的只读句柄。
#[derive(Clone, Copy)]
pub struct Object {
    ptr: *const ffi::sysc_object,
}

impl Object {
    unsafe fn from_raw(ptr: *const ffi::sysc_object) -> Option<Object> {
        if ptr.is_null() {
            None
        } else {
            Some(Object { ptr })
        }
    }

    /// 完整层次名，例如 `top.counter`。
    pub fn name(&self) -> String {
        unsafe { CStr::from_ptr(ffi::sysc_object_name(self.ptr)) }
            .to_string_lossy()
            .into_owned()
    }

    /// 不含层次的短名。
    pub fn basename(&self) -> String {
        unsafe { CStr::from_ptr(ffi::sysc_object_basename(self.ptr)) }
            .to_string_lossy()
            .into_owned()
    }

    /// 对象类别字符串，例如 `sc_module`。
    pub fn kind(&self) -> String {
        unsafe { CStr::from_ptr(ffi::sysc_object_kind(self.ptr)) }
            .to_string_lossy()
            .into_owned()
    }

    pub fn child_count(&self) -> usize {
        unsafe { ffi::sysc_object_child_count(self.ptr) }
    }

    pub fn child(&self, index: usize) -> Option<Object> {
        unsafe { Object::from_raw(ffi::sysc_object_child(self.ptr, index)) }
    }

    pub fn children(&self) -> Vec<Object> {
        (0..self.child_count())
            .filter_map(|index| self.child(index))
            .collect()
    }
}

/// 顶层对象列表（在 elaboration 之后调用更有意义）。
pub fn top_level_objects() -> Vec<Object> {
    let count = unsafe { ffi::sysc_top_level_count() };
    (0..count)
        .filter_map(|index| unsafe { Object::from_raw(ffi::sysc_top_level_at(index)) })
        .collect()
}

/// 按完整层次名查找对象。
pub fn find_object(name: &str) -> Option<Object> {
    let name = cstring(name);
    unsafe { Object::from_raw(ffi::sysc_find_object(name.as_ptr())) }
}

fn report(severity: i32, id: &str, message: &str) {
    let id = cstring(id);
    let message = cstring(message);
    unsafe { ffi::sysc_report(severity, id.as_ptr(), message.as_ptr()) };
}

pub fn report_info(id: &str, message: &str) {
    report(0, id, message);
}

pub fn report_warning(id: &str, message: &str) {
    report(1, id, message);
}

pub fn report_error(id: &str, message: &str) {
    report(2, id, message);
}

pub fn report_fatal(id: &str, message: &str) {
    report(3, id, message);
}
