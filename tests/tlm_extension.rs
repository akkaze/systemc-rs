//! TLM 扩展 ABI 与原生 C++ `tlm_extension<T>` 的互操作测试。

use std::ffi::c_void;
use std::sync::atomic::{AtomicUsize, Ordering};

use systemc_sys as ffi;
// 测试只直接调用 FFI；显式链接本 crate 以带上 build.rs 编译的 C++ 适配库。
use systemc_rs as _;

const EXTENSION_KEY: u32 = 42;
static CLONES: AtomicUsize = AtomicUsize::new(0);
static DROPS: AtomicUsize = AtomicUsize::new(0);

#[repr(C)]
struct RustExtension {
    domain: u32,
}

extern "C" {
    fn sysc_example_rust_extension_domain(payload: *const ffi::sysc_tlm_payload, key: u32) -> i32;
    fn sysc_example_native_extension_assign(
        payload: *mut ffi::sysc_tlm_payload,
        domain: u32,
    ) -> i32;
    fn sysc_example_native_extension_domain(payload: *const ffi::sysc_tlm_payload) -> i32;
    fn sysc_example_payload_deep_copy_new(
        source: *const ffi::sysc_tlm_payload,
    ) -> *mut ffi::sysc_tlm_payload;
    fn sysc_example_payload_deep_copy_from(
        destination: *mut ffi::sysc_tlm_payload,
        source: *const ffi::sysc_tlm_payload,
    );
}

unsafe extern "C" fn clone_extension(value: *const c_void) -> *mut c_void {
    CLONES.fetch_add(1, Ordering::SeqCst);
    let source = &*(value as *const RustExtension);
    Box::into_raw(Box::new(RustExtension {
        domain: source.domain,
    })) as *mut c_void
}

unsafe extern "C" fn free_extension(value: *mut c_void) {
    DROPS.fetch_add(1, Ordering::SeqCst);
    drop(Box::from_raw(value as *mut RustExtension));
}

unsafe fn set_extension(payload: *mut ffi::sysc_tlm_payload, domain: u32) {
    let value = Box::into_raw(Box::new(RustExtension { domain })) as *mut c_void;
    let status = ffi::sysc_tlm_payload_extension_set(
        payload,
        EXTENSION_KEY,
        value,
        Some(clone_extension),
        Some(free_extension),
    );
    assert_eq!(status, 1);
}

#[test]
fn rust_and_native_extensions_survive_deep_copy() {
    let source = unsafe { ffi::sysc_tlm_payload_new() };
    assert!(!source.is_null());
    assert_eq!(
        unsafe { sysc_example_rust_extension_domain(source, EXTENSION_KEY) },
        -1
    );

    // Rust 扩展由 shim 容器持有，C++ 通过显式约定的 key 读取。
    unsafe {
        set_extension(source, 7);
        assert_eq!(sysc_example_rust_extension_domain(source, EXTENSION_KEY), 7);

        // 原生扩展在 payload 构造后才注册，验证 resize_extensions 路径。
        assert_eq!(sysc_example_native_extension_assign(source, 11), 1);
        assert_eq!(sysc_example_native_extension_domain(source), 11);
    }

    // 第一次深拷贝走两种扩展的 clone()。
    let copy = unsafe { sysc_example_payload_deep_copy_new(source) };
    assert!(!copy.is_null());
    assert_eq!(CLONES.load(Ordering::SeqCst), 1);
    assert_eq!(
        unsafe { sysc_example_rust_extension_domain(copy, EXTENSION_KEY) },
        7
    );
    assert_eq!(unsafe { sysc_example_native_extension_domain(copy) }, 11);

    // 替换同 key 的 Rust 值会立即释放旧值；再次深拷贝走 copy_from()。
    unsafe {
        set_extension(source, 9);
        assert_eq!(DROPS.load(Ordering::SeqCst), 1);
        assert_eq!(sysc_example_native_extension_assign(source, 21), 1);
        sysc_example_payload_deep_copy_from(copy, source);
    }
    assert_eq!(CLONES.load(Ordering::SeqCst), 2);
    assert_eq!(DROPS.load(Ordering::SeqCst), 2);
    assert_eq!(
        unsafe { sysc_example_rust_extension_domain(copy, EXTENSION_KEY) },
        9
    );
    assert_eq!(unsafe { sysc_example_native_extension_domain(copy) }, 21);

    // 深拷贝拥有独立值，修改副本不会影响源负载。
    unsafe {
        let copied = ffi::sysc_tlm_payload_extension_get(copy, EXTENSION_KEY) as *mut RustExtension;
        assert!(!copied.is_null());
        (*copied).domain = 10;
        assert_eq!(sysc_example_rust_extension_domain(copy, EXTENSION_KEY), 10);
        assert_eq!(sysc_example_rust_extension_domain(source, EXTENSION_KEY), 9);

        assert_ne!(
            ffi::sysc_tlm_payload_extension_remove(source, EXTENSION_KEY),
            0
        );
        assert_eq!(DROPS.load(Ordering::SeqCst), 3);
        assert_eq!(
            ffi::sysc_tlm_payload_extension_remove(source, EXTENSION_KEY),
            0
        );
        assert!(ffi::sysc_tlm_payload_extension_get(source, EXTENSION_KEY).is_null());

        ffi::sysc_tlm_payload_free(copy);
        assert_eq!(DROPS.load(Ordering::SeqCst), 4);
        ffi::sysc_tlm_payload_free(source);
    }
    assert_eq!(DROPS.load(Ordering::SeqCst), 4);
}
