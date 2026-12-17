//! `systemc-rs`：SystemC 的安全 Rust 高层封装。
//!
//! 本 crate 建立在原始 FFI 绑定 [`systemc_sys`] 之上，提供类型化信号、
//! 模块进程注册、时钟、事件、VCD 追踪以及仿真控制接口。
//!
//! # 示例
//!
//! ```no_run
//! use systemc_rs::{Clock, Module, Signal, Simulator, Time};
//!
//! let clock = Clock::new("clock", Time::from_ns(10.0));
//! let reset = Signal::<bool>::with_initial("reset", false);
//! let count = Signal::<u32>::new("count");
//!
//! let counter = Module::new("counter");
//! counter.method("tick", &[clock.posedge_event()], true, {
//!     let reset = reset.clone();
//!     let count = count.clone();
//!     move || {
//!         if reset.read() {
//!             count.write(0);
//!         } else {
//!             let next = count.read().wrapping_add(1);
//!             count.write(next);
//!         }
//!     }
//! });
//!
//! Simulator::run(Time::from_ns(100.0));
//! ```
//!
//! # 约束
//!
//! * SystemC 内核状态是进程级全局的，一个进程只能完成一次仿真的完整生命周期；
//! * 信号、模块、时钟等对象与仿真进程同生命周期，不做显式释放；
//! * 结构（信号、模块、进程注册）必须在第一次 `Simulator::run` 之前完成。

mod analysis;
mod channel;
mod clock;
mod event;
mod hierarchy;
mod interop;
mod module;
mod process;
mod signal;
mod sim;
mod sync;
mod time;
mod trace;
mod util;

pub mod tlm;

pub use analysis::{AnalysisPort, AnalysisSubscriber, AnalysisValue};
pub use channel::{ChannelValue, Fifo, Port, PortDirection};
pub use clock::Clock;
pub use event::Event;
pub use hierarchy::{
    find_object, report_error, report_fatal, report_info, report_warning, top_level_objects, Object,
};
pub use interop::BindStatus;
pub use module::Module;
pub use process::{spawn_thread, Process};
pub use signal::{Signal, SignalValue};
pub use sim::{
    wait, wait_all, wait_all_timeout, wait_any, wait_any_timeout, wait_delta, wait_event,
    wait_timeout, Simulator,
};
pub use sync::{Mutex, Semaphore};
#[cfg(feature = "macros")]
pub use systemc_rs_macros::sc_module;
pub use time::Time;
pub use trace::TraceFile;

/// 原始 FFI 绑定。
pub use systemc_sys;
