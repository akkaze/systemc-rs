//! TLM-2.0：通用负载、LT/AT 传输、DMI 与 debug transport。
//!
//! 每个 [`TlmTarget`] 持有 `tlm_target_socket`，每个 [`TlmInitiator`] 持有
//! `tlm_initiator_socket`，通过 [`TlmInitiator::bind`] 绑定。所有回调都必须在
//! 第一次推进仿真之前注册。

mod custom;
mod extension;

pub use custom::{
    CustomPhase, CustomProtocol, CustomTlmInitiator, CustomTlmTarget, CustomTransaction,
    CustomTransactionRef,
};
pub use extension::NativeExtension;

use std::cell::RefCell;
use std::ffi::c_void;
use std::marker::PhantomData;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr::NonNull;
use std::slice;

use systemc_sys as ffi;

use crate::interop::BindStatus;
use crate::time::Time;
use crate::util::{cstring, non_null};

/// TLM-2.0 传输命令。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    Read,
    Write,
    Ignore,
}

impl Command {
    fn to_raw(self) -> i32 {
        match self {
            Command::Read => ffi::sysc_tlm_command::SYSC_TLM_READ as i32,
            Command::Write => ffi::sysc_tlm_command::SYSC_TLM_WRITE as i32,
            Command::Ignore => ffi::sysc_tlm_command::SYSC_TLM_IGNORE as i32,
        }
    }

    fn from_raw(value: i32) -> Command {
        match value {
            0 => Command::Read,
            1 => Command::Write,
            _ => Command::Ignore,
        }
    }
}

/// TLM-2.0 响应状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Response {
    Incomplete,
    Ok,
    AddressError,
    CommandError,
    BurstError,
    ByteEnableError,
    GenericError,
}

impl Response {
    fn from_raw(value: i32) -> Response {
        match value {
            1 => Response::Ok,
            2 => Response::AddressError,
            3 => Response::CommandError,
            4 => Response::BurstError,
            5 => Response::ByteEnableError,
            6 => Response::GenericError,
            _ => Response::Incomplete,
        }
    }

    fn to_raw(self) -> i32 {
        match self {
            Response::Incomplete => 0,
            Response::Ok => 1,
            Response::AddressError => 2,
            Response::CommandError => 3,
            Response::BurstError => 4,
            Response::ByteEnableError => 5,
            Response::GenericError => 6,
        }
    }
}

/// TLM-2.0 协议阶段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Uninitialized,
    BeginReq,
    EndReq,
    BeginResp,
    EndResp,
}

impl Phase {
    fn from_raw(value: i32) -> Phase {
        match value {
            1 => Phase::BeginReq,
            2 => Phase::EndReq,
            3 => Phase::BeginResp,
            4 => Phase::EndResp,
            _ => Phase::Uninitialized,
        }
    }

    fn to_raw(self) -> i32 {
        match self {
            Phase::Uninitialized => 0,
            Phase::BeginReq => 1,
            Phase::EndReq => 2,
            Phase::BeginResp => 3,
            Phase::EndResp => 4,
        }
    }
}

/// 传输调用的同步结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sync {
    Accepted,
    Updated,
    Completed,
}

impl Sync {
    fn from_raw(value: i32) -> Sync {
        match value {
            1 => Sync::Updated,
            2 => Sync::Completed,
            _ => Sync::Accepted,
        }
    }
}

/// DMI（Direct Memory Interface）授权信息。
///
/// `pointer` 指向目标端直接暴露的内存；只在目标端授权范围内有效。
#[derive(Debug, Clone, Copy)]
pub struct Dmi {
    pub start_address: u64,
    pub end_address: u64,
    pub pointer: *mut u8,
    pub read_allowed: bool,
    pub write_allowed: bool,
    pub read_latency: Time,
    pub write_latency: Time,
}

impl Default for Dmi {
    fn default() -> Dmi {
        Dmi {
            start_address: 0,
            end_address: 0,
            pointer: std::ptr::null_mut(),
            read_allowed: false,
            write_allowed: false,
            read_latency: Time::ZERO,
            write_latency: Time::ZERO,
        }
    }
}

impl Dmi {
    fn from_raw(raw: &ffi::sysc_tlm_dmi) -> Dmi {
        Dmi {
            start_address: raw.start_address,
            end_address: raw.end_address,
            pointer: raw.pointer,
            read_allowed: raw.read_allowed != 0,
            write_allowed: raw.write_allowed != 0,
            read_latency: Time::from_seconds(raw.read_latency_s),
            write_latency: Time::from_seconds(raw.write_latency_s),
        }
    }

    fn write_raw(&self, raw: &mut ffi::sysc_tlm_dmi) {
        raw.start_address = self.start_address;
        raw.end_address = self.end_address;
        raw.pointer = self.pointer;
        raw.read_allowed = i32::from(self.read_allowed);
        raw.write_allowed = i32::from(self.write_allowed);
        raw.read_latency_s = self.read_latency.as_seconds();
        raw.write_latency_s = self.write_latency.as_seconds();
    }
}

/// 借用的 TLM 负载视图，只在回调或传输调用期间有效。
pub struct TransactionRef<'a> {
    ptr: NonNull<ffi::sysc_tlm_payload>,
    _marker: PhantomData<&'a mut ()>,
}

impl<'a> TransactionRef<'a> {
    unsafe fn from_raw(ptr: *mut ffi::sysc_tlm_payload) -> TransactionRef<'a> {
        TransactionRef {
            ptr: non_null(ptr, "TLM payload"),
            _marker: PhantomData,
        }
    }

    pub fn command(&self) -> Command {
        Command::from_raw(unsafe { ffi::sysc_tlm_payload_command(self.ptr.as_ptr()) })
    }

    pub fn set_command(&self, command: Command) {
        unsafe { ffi::sysc_tlm_payload_set_command(self.ptr.as_ptr(), command.to_raw()) };
    }

    pub fn address(&self) -> u64 {
        unsafe { ffi::sysc_tlm_payload_address(self.ptr.as_ptr()) }
    }

    pub fn set_address(&self, address: u64) {
        unsafe { ffi::sysc_tlm_payload_set_address(self.ptr.as_ptr(), address) };
    }

    pub fn data_length(&self) -> usize {
        unsafe { ffi::sysc_tlm_payload_data_length(self.ptr.as_ptr()) as usize }
    }

    pub fn data(&self) -> &[u8] {
        let length = self.data_length();
        let data = unsafe { ffi::sysc_tlm_payload_data(self.ptr.as_ptr()) };
        unsafe { slice::from_raw_parts(data, length) }
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        let length = self.data_length();
        let data = unsafe { ffi::sysc_tlm_payload_data(self.ptr.as_ptr()) };
        unsafe { slice::from_raw_parts_mut(data, length) }
    }

    pub fn streaming_width(&self) -> usize {
        unsafe { ffi::sysc_tlm_payload_streaming_width(self.ptr.as_ptr()) as usize }
    }

    pub fn set_streaming_width(&self, width: usize) {
        unsafe { ffi::sysc_tlm_payload_set_streaming_width(self.ptr.as_ptr(), width as u32) };
    }

    pub fn byte_enable(&self) -> Option<&[u8]> {
        let length =
            unsafe { ffi::sysc_tlm_payload_byte_enable_length(self.ptr.as_ptr()) } as usize;
        if length == 0 {
            return None;
        }
        let data = unsafe { ffi::sysc_tlm_payload_byte_enable(self.ptr.as_ptr()) };
        Some(unsafe { slice::from_raw_parts(data, length) })
    }

    pub fn byte_enable_mut(&mut self) -> Option<&mut [u8]> {
        let length =
            unsafe { ffi::sysc_tlm_payload_byte_enable_length(self.ptr.as_ptr()) } as usize;
        if length == 0 {
            return None;
        }
        let data = unsafe { ffi::sysc_tlm_payload_byte_enable(self.ptr.as_ptr()) };
        Some(unsafe { slice::from_raw_parts_mut(data, length) })
    }

    pub fn response(&self) -> Response {
        Response::from_raw(unsafe { ffi::sysc_tlm_payload_response(self.ptr.as_ptr()) })
    }

    pub fn set_response(&self, response: Response) {
        unsafe { ffi::sysc_tlm_payload_set_response(self.ptr.as_ptr(), response.to_raw()) };
    }

    pub fn dmi_allowed(&self) -> bool {
        unsafe { ffi::sysc_tlm_payload_dmi_allowed(self.ptr.as_ptr()) != 0 }
    }

    pub fn set_dmi_allowed(&self, allowed: bool) {
        unsafe { ffi::sysc_tlm_payload_set_dmi_allowed(self.ptr.as_ptr(), i32::from(allowed)) };
    }

    /// 读取按 Rust 类型区分的自定义扩展。
    pub fn extension<T: 'static>(&self) -> Option<&T> {
        unsafe { extension::get::<T>(self.ptr.as_ptr()).as_ref() }
    }

    /// 可变读取自定义扩展。
    pub fn extension_mut<T: 'static>(&mut self) -> Option<&mut T> {
        unsafe { extension::get::<T>(self.ptr.as_ptr()).as_mut() }
    }

    /// 设置扩展；旧值由负载释放，GP 深拷贝时通过 `Clone` 复制新值。
    pub fn set_extension<T: Clone + 'static>(&mut self, value: T) {
        extension::set(self.ptr.as_ptr(), value);
    }

    /// 移除并释放指定类型的扩展，返回扩展是否存在。
    pub fn remove_extension<T: 'static>(&mut self) -> bool {
        extension::remove::<T>(self.ptr.as_ptr())
    }

    /// 通过 C++ 适配器读取原生 `tlm_extension<T>` 的映射视图。
    pub fn native_extension<T: NativeExtension>(&self) -> Option<&T> {
        unsafe { extension::get_native::<T>(self.ptr.as_ptr()).as_ref() }
    }

    /// 可变读取原生扩展的映射视图，修改直接写回 C++ 数据区域。
    pub fn native_extension_mut<T: NativeExtension>(&mut self) -> Option<&mut T> {
        unsafe { extension::get_native::<T>(self.ptr.as_ptr()).as_mut() }
    }
}

/// 由发起端拥有并交给 TLM 传输使用的负载。
///
/// 数据缓冲区由 Rust 侧持有，调用传输接口前会自动同步到负载。
pub struct Transaction {
    ptr: NonNull<ffi::sysc_tlm_payload>,
    data: Vec<u8>,
    byte_enable: Option<Vec<u8>>,
}

impl Transaction {
    /// 创建空负载，命令为 ``Ignore``。
    pub fn new() -> Transaction {
        Transaction {
            ptr: non_null(unsafe { ffi::sysc_tlm_payload_new() }, "TLM payload"),
            data: Vec::new(),
            byte_enable: None,
        }
    }

    /// 创建读事务，数据缓冲区初始化为 0。
    pub fn read(address: u64, length: usize) -> Transaction {
        let mut transaction = Transaction::new();
        transaction.set_command(Command::Read);
        transaction.set_address(address);
        transaction.data = vec![0; length];
        transaction.set_streaming_width(length.max(1));
        transaction
    }

    /// 创建写事务。
    pub fn write(address: u64, data: Vec<u8>) -> Transaction {
        let mut transaction = Transaction::new();
        transaction.set_command(Command::Write);
        transaction.set_address(address);
        transaction.data = data;
        let length = transaction.data.len();
        transaction.set_streaming_width(length.max(1));
        transaction
    }

    /// 字节使能（可选），长度需与数据一致或为 1。
    pub fn set_byte_enable(&mut self, enable: Vec<u8>) {
        self.byte_enable = Some(enable);
    }

    pub fn command(&self) -> Command {
        unsafe { Command::from_raw(ffi::sysc_tlm_payload_command(self.ptr.as_ptr())) }
    }

    pub fn set_command(&mut self, command: Command) {
        unsafe { ffi::sysc_tlm_payload_set_command(self.ptr.as_ptr(), command.to_raw()) };
    }

    pub fn address(&self) -> u64 {
        unsafe { ffi::sysc_tlm_payload_address(self.ptr.as_ptr()) }
    }

    pub fn set_address(&mut self, address: u64) {
        unsafe { ffi::sysc_tlm_payload_set_address(self.ptr.as_ptr(), address) };
    }

    pub fn data(&self) -> &[u8] {
        &self.data
    }

    pub fn data_mut(&mut self) -> &mut [u8] {
        &mut self.data
    }

    pub fn streaming_width(&self) -> usize {
        unsafe { ffi::sysc_tlm_payload_streaming_width(self.ptr.as_ptr()) as usize }
    }

    pub fn set_streaming_width(&mut self, width: usize) {
        unsafe { ffi::sysc_tlm_payload_set_streaming_width(self.ptr.as_ptr(), width as u32) };
    }

    pub fn response(&self) -> Response {
        Response::from_raw(unsafe { ffi::sysc_tlm_payload_response(self.ptr.as_ptr()) })
    }

    pub fn set_response(&mut self, response: Response) {
        unsafe { ffi::sysc_tlm_payload_set_response(self.ptr.as_ptr(), response.to_raw()) };
    }

    pub fn dmi_allowed(&self) -> bool {
        unsafe { ffi::sysc_tlm_payload_dmi_allowed(self.ptr.as_ptr()) != 0 }
    }

    pub fn set_dmi_allowed(&mut self, allowed: bool) {
        unsafe { ffi::sysc_tlm_payload_set_dmi_allowed(self.ptr.as_ptr(), i32::from(allowed)) };
    }

    /// 读取按 Rust 类型区分的自定义扩展。
    pub fn extension<T: 'static>(&self) -> Option<&T> {
        unsafe { extension::get::<T>(self.ptr.as_ptr()).as_ref() }
    }

    /// 可变读取自定义扩展。
    pub fn extension_mut<T: 'static>(&mut self) -> Option<&mut T> {
        unsafe { extension::get::<T>(self.ptr.as_ptr()).as_mut() }
    }

    /// 设置扩展；旧值由负载释放，GP 深拷贝时通过 `Clone` 复制新值。
    pub fn set_extension<T: Clone + 'static>(&mut self, value: T) {
        extension::set(self.ptr.as_ptr(), value);
    }

    /// 移除并释放指定类型的扩展，返回扩展是否存在。
    pub fn remove_extension<T: 'static>(&mut self) -> bool {
        extension::remove::<T>(self.ptr.as_ptr())
    }

    /// 通过 C++ 适配器读取原生 `tlm_extension<T>` 的映射视图。
    pub fn native_extension<T: NativeExtension>(&self) -> Option<&T> {
        unsafe { extension::get_native::<T>(self.ptr.as_ptr()).as_ref() }
    }

    /// 可变读取原生扩展的映射视图，修改直接写回 C++ 数据区域。
    pub fn native_extension_mut<T: NativeExtension>(&mut self) -> Option<&mut T> {
        unsafe { extension::get_native::<T>(self.ptr.as_ptr()).as_mut() }
    }

    /// 借出负载视图（生命周期受 `&mut self` 约束）。
    pub fn as_ref(&mut self) -> TransactionRef<'_> {
        self.sync();
        TransactionRef {
            ptr: self.ptr,
            _marker: PhantomData,
        }
    }

    /// 把 Rust 缓冲区指针同步到 C++ 负载。
    fn sync(&mut self) {
        let length = self.data.len();
        unsafe {
            ffi::sysc_tlm_payload_set_data(
                self.ptr.as_ptr(),
                self.data.as_mut_ptr(),
                length as u32,
            );
        }
        match &mut self.byte_enable {
            Some(enable) => unsafe {
                ffi::sysc_tlm_payload_set_byte_enable(
                    self.ptr.as_ptr(),
                    enable.as_mut_ptr(),
                    enable.len() as u32,
                );
            },
            None => unsafe {
                ffi::sysc_tlm_payload_set_byte_enable(self.ptr.as_ptr(), std::ptr::null_mut(), 0);
            },
        }
    }
}

impl Default for Transaction {
    fn default() -> Transaction {
        Transaction::new()
    }
}

impl Drop for Transaction {
    fn drop(&mut self) {
        unsafe { ffi::sysc_tlm_payload_free(self.ptr.as_ptr()) };
    }
}

type BTransportCallback = dyn for<'a> FnMut(TransactionRef<'a>, &mut Time);
type NbTransportCallback = dyn for<'a> FnMut(TransactionRef<'a>, &mut Phase, &mut Time) -> Sync;
type GetDmiCallback = dyn for<'a> FnMut(TransactionRef<'a>, &mut Dmi) -> bool;
type DebugCallback = dyn for<'a> FnMut(TransactionRef<'a>) -> u32;
type InvalidateCallback = dyn FnMut(u64, u64);

/// TLM-2.0 目标端，承载 `tlm_target_socket` 与前向接口回调。
// 外层 Box 为 C ABI 提供瘦指针，不能按普通 Vec<Box<T>> 去掉。
#[allow(clippy::vec_box)]
pub struct TlmTarget {
    ptr: NonNull<ffi::sysc_tlm_target>,
    b_transport_callbacks: RefCell<Vec<Box<Box<BTransportCallback>>>>,
    nb_fw_callbacks: RefCell<Vec<Box<Box<NbTransportCallback>>>>,
    dmi_callbacks: RefCell<Vec<Box<Box<GetDmiCallback>>>>,
    dbg_callbacks: RefCell<Vec<Box<Box<DebugCallback>>>>,
}

impl TlmTarget {
    pub fn new(name: &str) -> TlmTarget {
        let name = cstring(name);
        TlmTarget {
            ptr: non_null(
                unsafe { ffi::sysc_tlm_target_new(name.as_ptr()) },
                "TLM target",
            ),
            b_transport_callbacks: RefCell::new(Vec::new()),
            nb_fw_callbacks: RefCell::new(Vec::new()),
            dmi_callbacks: RefCell::new(Vec::new()),
            dbg_callbacks: RefCell::new(Vec::new()),
        }
    }

    pub fn name(&self) -> String {
        unsafe { std::ffi::CStr::from_ptr(ffi::sysc_tlm_target_name(self.ptr.as_ptr())) }
            .to_string_lossy()
            .into_owned()
    }

    /// 让 C++ 模块的发起端套接字绑定到本目标端，`path` 形如 `"cpp_cpu.initiator"`。
    ///
    /// 绑定后 C++ 侧发起的 `b_transport` / `nb_transport_fw` 会进入本端回调。
    /// 必须在推进仿真之前调用。
    pub fn bind_external(&self, path: &str) -> BindStatus {
        let path = cstring(path);
        let raw = unsafe { ffi::sysc_tlm_target_bind_external(self.ptr.as_ptr(), path.as_ptr()) };
        BindStatus::from_raw(raw)
    }

    /// 注册阻塞传输（LT）回调。
    pub fn on_b_transport<F>(&self, callback: F)
    where
        F: for<'a> FnMut(TransactionRef<'a>, &mut Time) + 'static,
    {
        let boxed: Box<Box<BTransportCallback>> = Box::new(Box::new(callback));
        let user = (&*boxed) as *const Box<BTransportCallback> as *mut c_void;
        unsafe {
            ffi::sysc_tlm_target_set_b_transport(
                self.ptr.as_ptr(),
                Some(b_transport_trampoline),
                user,
            );
        }
        self.b_transport_callbacks.borrow_mut().push(boxed);
    }

    /// 注册前向非阻塞传输（AT）回调。
    pub fn on_nb_transport_fw<F>(&self, callback: F)
    where
        F: for<'a> FnMut(TransactionRef<'a>, &mut Phase, &mut Time) -> Sync + 'static,
    {
        let boxed: Box<Box<NbTransportCallback>> = Box::new(Box::new(callback));
        let user = (&*boxed) as *const Box<NbTransportCallback> as *mut c_void;
        unsafe {
            ffi::sysc_tlm_target_set_nb_transport_fw(
                self.ptr.as_ptr(),
                Some(nb_transport_trampoline),
                user,
            );
        }
        self.nb_fw_callbacks.borrow_mut().push(boxed);
    }

    /// 注册 DMI 授权回调；返回 ``true`` 表示授权成功。
    pub fn on_get_direct_mem_ptr<F>(&self, callback: F)
    where
        F: for<'a> FnMut(TransactionRef<'a>, &mut Dmi) -> bool + 'static,
    {
        let boxed: Box<Box<GetDmiCallback>> = Box::new(Box::new(callback));
        let user = (&*boxed) as *const Box<GetDmiCallback> as *mut c_void;
        unsafe {
            ffi::sysc_tlm_target_set_get_dmi(self.ptr.as_ptr(), Some(get_dmi_trampoline), user);
        }
        self.dmi_callbacks.borrow_mut().push(boxed);
    }

    /// 注册 debug transport 回调，返回实际传输的字节数。
    pub fn on_transport_dbg<F>(&self, callback: F)
    where
        F: for<'a> FnMut(TransactionRef<'a>) -> u32 + 'static,
    {
        let boxed: Box<Box<DebugCallback>> = Box::new(Box::new(callback));
        let user = (&*boxed) as *const Box<DebugCallback> as *mut c_void;
        unsafe {
            ffi::sysc_tlm_target_set_transport_dbg(
                self.ptr.as_ptr(),
                Some(transport_dbg_trampoline),
                user,
            );
        }
        self.dbg_callbacks.borrow_mut().push(boxed);
    }

    pub(crate) fn as_ptr(&self) -> *mut ffi::sysc_tlm_target {
        self.ptr.as_ptr()
    }
}

/// TLM-2.0 发起端，承载 `tlm_initiator_socket` 与后向接口回调。
// 外层 Box 为 C ABI 提供瘦指针，不能按普通 Vec<Box<T>> 去掉。
#[allow(clippy::vec_box)]
pub struct TlmInitiator {
    ptr: NonNull<ffi::sysc_tlm_initiator>,
    nb_bw_callbacks: RefCell<Vec<Box<Box<NbTransportCallback>>>>,
    invalidate_callbacks: RefCell<Vec<Box<Box<InvalidateCallback>>>>,
}

impl TlmInitiator {
    pub fn new(name: &str) -> TlmInitiator {
        let name = cstring(name);
        TlmInitiator {
            ptr: non_null(
                unsafe { ffi::sysc_tlm_initiator_new(name.as_ptr()) },
                "TLM initiator",
            ),
            nb_bw_callbacks: RefCell::new(Vec::new()),
            invalidate_callbacks: RefCell::new(Vec::new()),
        }
    }

    pub fn name(&self) -> String {
        unsafe { std::ffi::CStr::from_ptr(ffi::sysc_tlm_initiator_name(self.ptr.as_ptr())) }
            .to_string_lossy()
            .into_owned()
    }

    /// 绑定目标端，必须在第一次推进仿真之前调用。
    pub fn bind(&self, target: &TlmTarget) {
        unsafe { ffi::sysc_tlm_bind(self.ptr.as_ptr(), target.as_ptr()) };
    }

    /// 绑定到 C++ 模块的目标套接字，`path` 形如 `"cpp_mem.target"`。
    ///
    /// 支持 `tlm_target_socket<>` 及其派生类（如 `tlm_utils::simple_target_socket`），
    /// 因此可以直接对接既有的 LT/AT C++ 模型。必须在推进仿真之前调用。
    pub fn bind_external(&self, path: &str) -> BindStatus {
        let path = cstring(path);
        let raw =
            unsafe { ffi::sysc_tlm_initiator_bind_external(self.ptr.as_ptr(), path.as_ptr()) };
        BindStatus::from_raw(raw)
    }

    /// 注册后向非阻塞传输（AT）回调。
    pub fn on_nb_transport_bw<F>(&self, callback: F)
    where
        F: for<'a> FnMut(TransactionRef<'a>, &mut Phase, &mut Time) -> Sync + 'static,
    {
        let boxed: Box<Box<NbTransportCallback>> = Box::new(Box::new(callback));
        let user = (&*boxed) as *const Box<NbTransportCallback> as *mut c_void;
        unsafe {
            ffi::sysc_tlm_initiator_set_nb_transport_bw(
                self.ptr.as_ptr(),
                Some(nb_transport_trampoline),
                user,
            );
        }
        self.nb_bw_callbacks.borrow_mut().push(boxed);
    }

    /// 注册 DMI 失效通知回调。
    pub fn on_invalidate_dmi<F>(&self, callback: F)
    where
        F: FnMut(u64, u64) + 'static,
    {
        let boxed: Box<Box<InvalidateCallback>> = Box::new(Box::new(callback));
        let user = (&*boxed) as *const Box<InvalidateCallback> as *mut c_void;
        unsafe {
            ffi::sysc_tlm_initiator_set_invalidate_dmi(
                self.ptr.as_ptr(),
                Some(invalidate_dmi_trampoline),
                user,
            );
        }
        self.invalidate_callbacks.borrow_mut().push(boxed);
    }

    /// 阻塞传输（LT）。
    pub fn b_transport(&self, transaction: &mut Transaction, delay: &mut Time) {
        transaction.sync();
        let mut seconds = delay.as_seconds();
        unsafe {
            ffi::sysc_tlm_initiator_b_transport(
                self.ptr.as_ptr(),
                transaction.ptr.as_ptr(),
                &mut seconds,
            );
        }
        *delay = Time::from_seconds(seconds);
    }

    /// 前向非阻塞传输（AT）。
    pub fn nb_transport_fw(
        &self,
        transaction: &mut Transaction,
        phase: &mut Phase,
        delay: &mut Time,
    ) -> Sync {
        transaction.sync();
        let mut seconds = delay.as_seconds();
        let mut phase_raw = phase.to_raw();
        let sync = unsafe {
            ffi::sysc_tlm_initiator_nb_transport_fw(
                self.ptr.as_ptr(),
                transaction.ptr.as_ptr(),
                &mut phase_raw,
                &mut seconds,
            )
        };
        *phase = Phase::from_raw(phase_raw);
        *delay = Time::from_seconds(seconds);
        Sync::from_raw(sync)
    }

    /// DMI 请求。
    pub fn get_direct_mem_ptr(&self, transaction: &mut Transaction, dmi: &mut Dmi) -> bool {
        transaction.sync();
        let mut raw = ffi::sysc_tlm_dmi {
            start_address: 0,
            end_address: 0,
            pointer: std::ptr::null_mut(),
            read_allowed: 0,
            write_allowed: 0,
            read_latency_s: 0.0,
            write_latency_s: 0.0,
        };
        let granted = unsafe {
            ffi::sysc_tlm_initiator_get_dmi(self.ptr.as_ptr(), transaction.ptr.as_ptr(), &mut raw)
        } != 0;
        if granted {
            *dmi = Dmi::from_raw(&raw);
        }
        granted
    }

    /// Debug transport，返回实际传输的字节数。
    pub fn transport_dbg(&self, transaction: &mut Transaction) -> u32 {
        transaction.sync();
        unsafe {
            ffi::sysc_tlm_initiator_transport_dbg(self.ptr.as_ptr(), transaction.ptr.as_ptr())
        }
    }
}

unsafe extern "C" fn b_transport_trampoline(
    user: *mut c_void,
    payload: *mut ffi::sysc_tlm_payload,
    delay_s: *mut f64,
) {
    let callback = user as *mut Box<BTransportCallback>;
    let mut delay = Time::from_seconds(*delay_s);
    let result = catch_unwind(AssertUnwindSafe(|| {
        let transaction = TransactionRef::from_raw(payload);
        (*(*callback))(transaction, &mut delay);
    }));
    *delay_s = delay.as_seconds();
    if result.is_err() {
        eprintln!("systemc-rs: TLM b_transport 回调发生 panic，已请求停止仿真");
        ffi::sysc_stop();
    }
}

unsafe extern "C" fn nb_transport_trampoline(
    user: *mut c_void,
    payload: *mut ffi::sysc_tlm_payload,
    phase: *mut i32,
    delay_s: *mut f64,
) -> i32 {
    let callback = user as *mut Box<NbTransportCallback>;
    let mut delay = Time::from_seconds(*delay_s);
    let mut phase_value = Phase::from_raw(*phase);
    let mut sync = Sync::Accepted;
    let result = catch_unwind(AssertUnwindSafe(|| {
        let transaction = TransactionRef::from_raw(payload);
        sync = (*(*callback))(transaction, &mut phase_value, &mut delay);
    }));
    *phase = phase_value.to_raw();
    *delay_s = delay.as_seconds();
    if result.is_err() {
        eprintln!("systemc-rs: TLM nb_transport 回调发生 panic，已请求停止仿真");
        ffi::sysc_stop();
    }
    match sync {
        Sync::Accepted => 0,
        Sync::Updated => 1,
        Sync::Completed => 2,
    }
}

unsafe extern "C" fn get_dmi_trampoline(
    user: *mut c_void,
    payload: *mut ffi::sysc_tlm_payload,
    dmi: *mut ffi::sysc_tlm_dmi,
) -> i32 {
    let callback = user as *mut Box<GetDmiCallback>;
    let mut granted = false;
    let mut value = Dmi::default();
    let result = catch_unwind(AssertUnwindSafe(|| {
        let transaction = TransactionRef::from_raw(payload);
        granted = (*(*callback))(transaction, &mut value);
    }));
    if result.is_err() {
        eprintln!("systemc-rs: TLM DMI 回调发生 panic，已请求停止仿真");
        ffi::sysc_stop();
        return 0;
    }
    if granted {
        value.write_raw(&mut *dmi);
        1
    } else {
        0
    }
}

unsafe extern "C" fn transport_dbg_trampoline(
    user: *mut c_void,
    payload: *mut ffi::sysc_tlm_payload,
) -> u32 {
    let callback = user as *mut Box<DebugCallback>;
    let mut transferred = 0;
    let result = catch_unwind(AssertUnwindSafe(|| {
        let transaction = TransactionRef::from_raw(payload);
        transferred = (*(*callback))(transaction);
    }));
    if result.is_err() {
        eprintln!("systemc-rs: TLM debug 回调发生 panic，已请求停止仿真");
        ffi::sysc_stop();
        return 0;
    }
    transferred
}

unsafe extern "C" fn invalidate_dmi_trampoline(user: *mut c_void, start: u64, end: u64) {
    let callback = user as *mut Box<InvalidateCallback>;
    let result = catch_unwind(AssertUnwindSafe(|| {
        (*(*callback))(start, end);
    }));
    if result.is_err() {
        eprintln!("systemc-rs: TLM DMI 失效回调发生 panic，已请求停止仿真");
        ffi::sysc_stop();
    }
}

/// TLM 时间解耦（`tlm_utils::tlm_quantumkeeper`）。
///
/// LT 模型用它在本地时间偏离全局量子之前累积延迟，再统一同步。
pub struct QuantumKeeper {
    ptr: NonNull<ffi::sysc_quantum_keeper>,
}

impl QuantumKeeper {
    pub fn new() -> QuantumKeeper {
        QuantumKeeper {
            ptr: non_null(unsafe { ffi::sysc_quantum_keeper_new() }, "quantum keeper"),
        }
    }

    pub fn set_global_quantum(&self, quantum: Time) {
        let (value, unit) = quantum.to_ffi();
        unsafe { ffi::sysc_quantum_keeper_set_global_quantum(self.ptr.as_ptr(), value, unit) };
    }

    pub fn reset(&self) {
        unsafe { ffi::sysc_quantum_keeper_reset(self.ptr.as_ptr()) };
    }

    /// 累加本地延迟；超过量子时会自动同步。
    pub fn inc(&self, delay: Time) {
        let (value, unit) = delay.to_ffi();
        unsafe { ffi::sysc_quantum_keeper_inc(self.ptr.as_ptr(), value, unit) };
    }

    /// 把本地时间同步回 SystemC 调度器（只能在 `SC_THREAD` 中调用）。
    pub fn sync(&self) {
        unsafe { ffi::sysc_quantum_keeper_sync(self.ptr.as_ptr()) };
    }

    /// 本地偏移时间。
    pub fn local_time(&self) -> Time {
        Time::from_seconds(unsafe {
            ffi::sysc_quantum_keeper_local_time(self.ptr.as_ptr(), ffi::SYSC_SEC)
        })
    }

    /// 本地时间对应的绝对仿真时间。
    pub fn current_time(&self) -> Time {
        Time::from_seconds(unsafe {
            ffi::sysc_quantum_keeper_current_time(self.ptr.as_ptr(), ffi::SYSC_SEC)
        })
    }
}

impl Default for QuantumKeeper {
    fn default() -> QuantumKeeper {
        QuantumKeeper::new()
    }
}

/// TLM-1 FIFO（`tlm_fifo<T>` 的 put/get/peek 语义）。
pub struct TlmFifo<T: crate::channel::ChannelValue> {
    inner: crate::channel::Fifo<T>,
}

impl<T: crate::channel::ChannelValue> TlmFifo<T> {
    pub fn new(name: &str, size: i32) -> TlmFifo<T> {
        TlmFifo {
            inner: crate::channel::Fifo::new(name, size),
        }
    }

    pub fn put(&self, value: T) {
        self.inner.write(value);
    }

    pub fn get(&self) -> T {
        self.inner.read()
    }

    pub fn nb_put(&self, value: T) -> bool {
        self.inner.nb_write(value)
    }

    pub fn nb_get(&self) -> Option<T> {
        self.inner.nb_read()
    }

    pub fn peek(&self) -> T {
        self.inner.peek()
    }

    pub fn nb_peek(&self) -> Option<T> {
        self.inner.nb_peek()
    }

    pub fn num_available(&self) -> i32 {
        self.inner.num_available()
    }

    pub fn num_free(&self) -> i32 {
        self.inner.num_free()
    }
}

/// TLM 负载引用计数操作。
impl<'a> TransactionRef<'a> {
    pub fn acquire(&self) {
        unsafe { ffi::sysc_tlm_payload_acquire(self.ptr.as_ptr()) };
    }

    pub fn release(&self) {
        unsafe { ffi::sysc_tlm_payload_release(self.ptr.as_ptr()) };
    }

    pub fn ref_count(&self) -> i32 {
        unsafe { ffi::sysc_tlm_payload_ref_count(self.ptr.as_ptr()) }
    }
}
