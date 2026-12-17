//! 自定义 TLM 协议：独立 payload、数值 phase 与 LT/AT socket。

use std::cell::RefCell;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::NonNull;
use std::slice;

use systemc_sys as ffi;

use super::Sync;
use crate::time::Time;
use crate::util::{cstring, non_null};

/// shim 内置自定义协议的 Rust 标记。不同协议实例应使用不同的 ID。
///
/// Rust 泛型会在编译期阻止不同标记的 socket 相互绑定，C ABI 也会检查 ID。
/// 标记不会生成新的 C++ traits 类型；接入其它原生协议仍需编写 C++ 适配层。
pub trait CustomProtocol {
    const ID: u32;
}

/// 自定义协议的数值相位，由协议自行定义各取值的含义。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CustomPhase(pub u32);

impl CustomPhase {
    pub const fn new(code: u32) -> CustomPhase {
        CustomPhase(code)
    }

    pub const fn code(self) -> u32 {
        self.0
    }
}

/// 回调期间借用的自定义协议负载。
pub struct CustomTransactionRef<'a> {
    ptr: NonNull<ffi::sysc_tlm_custom_payload>,
    _marker: PhantomData<&'a mut ()>,
}

impl<'a> CustomTransactionRef<'a> {
    unsafe fn from_raw(ptr: *mut ffi::sysc_tlm_custom_payload) -> CustomTransactionRef<'a> {
        CustomTransactionRef {
            ptr: non_null(ptr, "custom TLM payload"),
            _marker: PhantomData,
        }
    }

    pub fn address(&self) -> u64 {
        unsafe { ffi::sysc_tlm_custom_payload_address(self.ptr.as_ptr()) }
    }

    pub fn set_address(&self, address: u64) {
        unsafe { ffi::sysc_tlm_custom_payload_set_address(self.ptr.as_ptr(), address) };
    }

    /// 协议自定义元数据，可用于安全域、优先级、序列号等带外信息。
    pub fn metadata(&self) -> u64 {
        unsafe { ffi::sysc_tlm_custom_payload_metadata(self.ptr.as_ptr()) }
    }

    pub fn set_metadata(&self, metadata: u64) {
        unsafe { ffi::sysc_tlm_custom_payload_set_metadata(self.ptr.as_ptr(), metadata) };
    }

    pub fn data_length(&self) -> usize {
        unsafe { ffi::sysc_tlm_custom_payload_data_length(self.ptr.as_ptr()) as usize }
    }

    pub fn data(&self) -> &[u8] {
        let data = unsafe { ffi::sysc_tlm_custom_payload_data(self.ptr.as_ptr()) };
        unsafe { slice::from_raw_parts(data, self.data_length()) }
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        let data = unsafe { ffi::sysc_tlm_custom_payload_data(self.ptr.as_ptr()) };
        unsafe { slice::from_raw_parts_mut(data, self.data_length()) }
    }
}

/// 由 Rust 拥有的自定义协议负载。
pub struct CustomTransaction {
    ptr: NonNull<ffi::sysc_tlm_custom_payload>,
    data: Vec<u8>,
}

impl CustomTransaction {
    pub fn new() -> CustomTransaction {
        CustomTransaction {
            ptr: non_null(
                unsafe { ffi::sysc_tlm_custom_payload_new() },
                "custom TLM payload",
            ),
            data: Vec::new(),
        }
    }

    pub fn with_data(address: u64, data: Vec<u8>) -> CustomTransaction {
        let mut transaction = CustomTransaction::new();
        transaction.set_address(address);
        transaction.data = data;
        transaction
    }

    pub fn address(&self) -> u64 {
        unsafe { ffi::sysc_tlm_custom_payload_address(self.ptr.as_ptr()) }
    }

    pub fn set_address(&mut self, address: u64) {
        unsafe { ffi::sysc_tlm_custom_payload_set_address(self.ptr.as_ptr(), address) };
    }

    pub fn metadata(&self) -> u64 {
        unsafe { ffi::sysc_tlm_custom_payload_metadata(self.ptr.as_ptr()) }
    }

    pub fn set_metadata(&mut self, metadata: u64) {
        unsafe { ffi::sysc_tlm_custom_payload_set_metadata(self.ptr.as_ptr(), metadata) };
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    pub fn set_data(&mut self, data: Vec<u8>) {
        self.data = data;
    }

    fn sync(&mut self) {
        unsafe {
            ffi::sysc_tlm_custom_payload_set_data(
                self.ptr.as_ptr(),
                self.data.as_mut_ptr(),
                self.data.len() as u32,
            );
        }
    }
}

impl Default for CustomTransaction {
    fn default() -> CustomTransaction {
        CustomTransaction::new()
    }
}

impl Drop for CustomTransaction {
    fn drop(&mut self) {
        unsafe { ffi::sysc_tlm_custom_payload_free(self.ptr.as_ptr()) };
    }
}

type CustomBTransportCallback = dyn for<'a> FnMut(CustomTransactionRef<'a>, &mut Time);
type CustomNbTransportCallback =
    dyn for<'a> FnMut(CustomTransactionRef<'a>, &mut CustomPhase, &mut Time) -> Sync;

/// 自定义协议目标端。
// 外层 Box 为 C ABI 提供瘦指针。
#[allow(clippy::vec_box)]
pub struct CustomTlmTarget<P: CustomProtocol> {
    ptr: NonNull<ffi::sysc_tlm_custom_target>,
    b_transport_callbacks: RefCell<Vec<Box<Box<CustomBTransportCallback>>>>,
    nb_fw_callbacks: RefCell<Vec<Box<Box<CustomNbTransportCallback>>>>,
    _protocol: PhantomData<P>,
}

impl<P: CustomProtocol> CustomTlmTarget<P> {
    pub fn new(name: &str) -> CustomTlmTarget<P> {
        let name = cstring(name);
        CustomTlmTarget {
            ptr: non_null(
                unsafe { ffi::sysc_tlm_custom_target_new(name.as_ptr(), P::ID) },
                "custom TLM target",
            ),
            b_transport_callbacks: RefCell::new(Vec::new()),
            nb_fw_callbacks: RefCell::new(Vec::new()),
            _protocol: PhantomData,
        }
    }

    pub fn name(&self) -> String {
        unsafe { std::ffi::CStr::from_ptr(ffi::sysc_tlm_custom_target_name(self.ptr.as_ptr())) }
            .to_string_lossy()
            .into_owned()
    }

    pub fn on_b_transport<F>(&self, callback: F)
    where
        F: for<'a> FnMut(CustomTransactionRef<'a>, &mut Time) + 'static,
    {
        let boxed: Box<Box<CustomBTransportCallback>> = Box::new(Box::new(callback));
        let user = (&*boxed) as *const Box<CustomBTransportCallback> as *mut c_void;
        unsafe {
            ffi::sysc_tlm_custom_target_set_b_transport(
                self.ptr.as_ptr(),
                Some(custom_b_transport_trampoline),
                user,
            );
        }
        self.b_transport_callbacks.borrow_mut().push(boxed);
    }

    pub fn on_nb_transport_fw<F>(&self, callback: F)
    where
        F: for<'a> FnMut(CustomTransactionRef<'a>, &mut CustomPhase, &mut Time) -> Sync + 'static,
    {
        let boxed: Box<Box<CustomNbTransportCallback>> = Box::new(Box::new(callback));
        let user = (&*boxed) as *const Box<CustomNbTransportCallback> as *mut c_void;
        unsafe {
            ffi::sysc_tlm_custom_target_set_nb_transport_fw(
                self.ptr.as_ptr(),
                Some(custom_nb_transport_trampoline),
                user,
            );
        }
        self.nb_fw_callbacks.borrow_mut().push(boxed);
    }
}

/// 自定义协议发起端。
// 外层 Box 为 C ABI 提供瘦指针。
#[allow(clippy::vec_box)]
pub struct CustomTlmInitiator<P: CustomProtocol> {
    ptr: NonNull<ffi::sysc_tlm_custom_initiator>,
    nb_bw_callbacks: RefCell<Vec<Box<Box<CustomNbTransportCallback>>>>,
    _protocol: PhantomData<P>,
}

impl<P: CustomProtocol> CustomTlmInitiator<P> {
    pub fn new(name: &str) -> CustomTlmInitiator<P> {
        let name = cstring(name);
        CustomTlmInitiator {
            ptr: non_null(
                unsafe { ffi::sysc_tlm_custom_initiator_new(name.as_ptr(), P::ID) },
                "custom TLM initiator",
            ),
            nb_bw_callbacks: RefCell::new(Vec::new()),
            _protocol: PhantomData,
        }
    }

    pub fn name(&self) -> String {
        unsafe { std::ffi::CStr::from_ptr(ffi::sysc_tlm_custom_initiator_name(self.ptr.as_ptr())) }
            .to_string_lossy()
            .into_owned()
    }

    /// 绑定相同协议标记的目标端。
    pub fn bind(&self, target: &CustomTlmTarget<P>) {
        let bound = unsafe { ffi::sysc_tlm_custom_bind(self.ptr.as_ptr(), target.ptr.as_ptr()) };
        assert_ne!(bound, 0, "systemc-rs: 自定义 TLM 协议 ID 不一致");
    }

    pub fn on_nb_transport_bw<F>(&self, callback: F)
    where
        F: for<'a> FnMut(CustomTransactionRef<'a>, &mut CustomPhase, &mut Time) -> Sync + 'static,
    {
        let boxed: Box<Box<CustomNbTransportCallback>> = Box::new(Box::new(callback));
        let user = (&*boxed) as *const Box<CustomNbTransportCallback> as *mut c_void;
        unsafe {
            ffi::sysc_tlm_custom_initiator_set_nb_transport_bw(
                self.ptr.as_ptr(),
                Some(custom_nb_transport_trampoline),
                user,
            );
        }
        self.nb_bw_callbacks.borrow_mut().push(boxed);
    }

    pub fn b_transport(&self, transaction: &mut CustomTransaction, delay: &mut Time) {
        transaction.sync();
        let mut seconds = delay.as_seconds();
        unsafe {
            ffi::sysc_tlm_custom_initiator_b_transport(
                self.ptr.as_ptr(),
                transaction.ptr.as_ptr(),
                &mut seconds,
            );
        }
        *delay = Time::from_seconds(seconds);
    }

    pub fn nb_transport_fw(
        &self,
        transaction: &mut CustomTransaction,
        phase: &mut CustomPhase,
        delay: &mut Time,
    ) -> Sync {
        transaction.sync();
        let mut seconds = delay.as_seconds();
        let sync = unsafe {
            ffi::sysc_tlm_custom_initiator_nb_transport_fw(
                self.ptr.as_ptr(),
                transaction.ptr.as_ptr(),
                &mut phase.0,
                &mut seconds,
            )
        };
        *delay = Time::from_seconds(seconds);
        Sync::from_raw(sync)
    }
}

unsafe extern "C" fn custom_b_transport_trampoline(
    user: *mut c_void,
    payload: *mut ffi::sysc_tlm_custom_payload,
    delay_s: *mut f64,
) {
    let callback = user as *mut Box<CustomBTransportCallback>;
    let mut delay = Time::from_seconds(*delay_s);
    let result = catch_unwind(AssertUnwindSafe(|| {
        let transaction = CustomTransactionRef::from_raw(payload);
        (*(*callback))(transaction, &mut delay);
    }));
    *delay_s = delay.as_seconds();
    if result.is_err() {
        eprintln!("systemc-rs: 自定义 TLM b_transport 回调发生 panic，已请求停止仿真");
        ffi::sysc_stop();
    }
}

unsafe extern "C" fn custom_nb_transport_trampoline(
    user: *mut c_void,
    payload: *mut ffi::sysc_tlm_custom_payload,
    phase: *mut u32,
    delay_s: *mut f64,
) -> i32 {
    let callback = user as *mut Box<CustomNbTransportCallback>;
    let mut delay = Time::from_seconds(*delay_s);
    let mut phase_value = CustomPhase(*phase);
    let mut sync = Sync::Accepted;
    let result = catch_unwind(AssertUnwindSafe(|| {
        let transaction = CustomTransactionRef::from_raw(payload);
        sync = (*(*callback))(transaction, &mut phase_value, &mut delay);
    }));
    *phase = phase_value.0;
    *delay_s = delay.as_seconds();
    if result.is_err() {
        eprintln!("systemc-rs: 自定义 TLM nb_transport 回调发生 panic，已请求停止仿真");
        ffi::sysc_stop();
    }
    match sync {
        Sync::Accepted => 0,
        Sync::Updated => 1,
        Sync::Completed => 2,
    }
}
