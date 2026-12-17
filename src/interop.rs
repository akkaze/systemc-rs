//! 与既有 C++ SystemC 模型互操作。
//!
//! SystemC 的对象树是全局可查询的（`sc_find_object`），因此 Rust 侧可以通过
//! **层次名**把信号、端口、时钟与 TLM 套接字接到已有的 C++ 模块上：
//!
//! ```text
//! C++ 模型                      Rust 模型
//! cpp_mem.target   ←────────────  TlmInitiator::bind_external("cpp_mem.target")
//! cpp_cpu.initiator ────────────►  TlmTarget::bind_external("cpp_cpu.initiator")
//! cpp_mem.clk      ←────────────  Clock::bind_external_port("cpp_mem.clk")
//! cpp_mem.value    ←────────────  Signal::<u32>::bind_external_port("cpp_mem.value")
//! ```
//!
//! 绑定必须在第一次推进仿真之前完成；C++ 模块本身需要在同一二进制中构造
//! （通常由 C++ 侧工厂函数完成）。

use std::fmt;

use systemc_sys as ffi;

/// 按层次名绑定的结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindStatus {
    /// 绑定成功。
    Ok,
    /// 层次名不存在：对象尚未创建，或路径拼写错误。
    NotFound,
    /// 对象存在，但类型不匹配（端口方向、值类型或套接字类型不同）。
    WrongKind,
}

impl BindStatus {
    pub(crate) fn from_raw(raw: ffi::sysc_bind_status) -> BindStatus {
        match raw {
            ffi::sysc_bind_status::SYSC_BIND_OK => BindStatus::Ok,
            ffi::sysc_bind_status::SYSC_BIND_NOT_FOUND => BindStatus::NotFound,
            _ => BindStatus::WrongKind,
        }
    }

    pub fn is_ok(self) -> bool {
        matches!(self, BindStatus::Ok)
    }
}

impl fmt::Display for BindStatus {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BindStatus::Ok => f.write_str("绑定成功"),
            BindStatus::NotFound => f.write_str("层次名不存在"),
            BindStatus::WrongKind => f.write_str("对象的 SystemC 类型不匹配"),
        }
    }
}

impl std::error::Error for BindStatus {}
