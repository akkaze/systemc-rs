# systemc-rs

[English](README.md) | 简体中文

[![crates.io](https://img.shields.io/crates/v/systemc-rs.svg)](https://crates.io/crates/systemc-rs)
[![docs.rs](https://img.shields.io/docsrs/systemc-rs)](https://docs.rs/systemc-rs)
[![license](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Accellera SystemC 仿真内核的安全 Rust 封装，建立在
[`systemc-sys`](https://crates.io/crates/systemc-sys) 之上。

用类型化信号、时钟、事件和模块进程搭建硬件模型，调度、delta 周期与仿真时间
交给原生 C++ 内核。

## 能力

- `Time`：飞秒整数时间、单位换算、算术运算与 `Display`
- `Signal<T>`：`bool`、`i32`、`u32`、`i64`、`u64`、`f32`、`f64`；支持初始值，
  `bool` 提供边沿事件
- `Clock`：周期、占空比、起始时间、边沿事件
- `Module`：用 Rust 闭包注册 `SC_METHOD` / `SC_THREAD`，支持动态敏感表与线程等待
  （`wait`、`wait_event`、`wait_timeout`、`wait_delta`）
- `Event`：独立用户事件，支持立即/延时通知与取消
- `Simulator`：定时推进、单 delta 推进、暂停/停止、当前时间、delta 计数
- `TraceFile`：信号与时钟的 VCD 波形追踪
- `tlm`：TLM-2.0 通用负载、target/initiator 套接字、`b_transport`、
  `nb_transport_fw/bw`、DMI、debug transport、负载引用计数
- `Port<T>`：`sc_in` / `sc_out` / `sc_inout` 端口，可绑定类型化信号
- `Fifo<T>`：阻塞/非阻塞 FIFO，支持 peek 与占用量查询
- `Mutex` / `Semaphore`：SystemC 同步原语
- `wait_all` / `wait_any`（含超时版本）：事件 and/or 列表
- `Process` / `spawn_thread`：进程句柄（`suspend` / `resume` / `kill` / `reset`）与动态进程
- `Object`、`top_level_objects`、`find_object`：层次结构查询
- `report_info` / `report_warning` / `report_error` / `report_fatal`：SystemC 报告
- `AnalysisPort` / `AnalysisSubscriber`：TLM-1 analysis 发布/订阅
- `tlm::TlmFifo`、`tlm::QuantumKeeper`：TLM-1 通道与 LT 时间解耦
- panic 隔离：回调 panic 不会穿过 C++ 栈展开，而是请求停止仿真

## 环境要求

- Rust 1.70 及以上
- C++17 编译器
- SystemC 2.3.x 或 3.0.x（通过 `SYSTEMC_HOME`、仓库内 `third_party/systemc`
  子仓或 `pkg-config systemc` 定位）

```toml
[dependencies]
systemc-rs = "0.3.0"
```

## 快速开始

```rust
use systemc_rs::{Clock, Module, Signal, Simulator, Time};

fn main() {
    let clock = Clock::new("clock", Time::from_ns(10.0));
    let reset = Signal::<bool>::with_initial("reset", true);
    let count = Signal::<u32>::new("count");

    let counter = Module::new("counter");
    counter.method("increment", &[clock.posedge_event()], true, {
        let (reset, count) = (reset.clone(), count.clone());
        move || {
            if reset.read() {
                count.write(0);
            } else {
                count.write(count.read().wrapping_add(1));
            }
        }
    });

    Simulator::run(Time::from_ns(25.0));
    reset.write(false);
    Simulator::run(Time::from_ns(100.0));
    println!("count = {}", count.read()); // count = 10
}
```

TLM-2.0 阻塞传输：

```rust
use systemc_rs::tlm::{Response, TlmInitiator, TlmTarget, Transaction, TransactionRef};
use systemc_rs::{Module, Simulator, Time};

let target = TlmTarget::new("mem");
target.on_b_transport(|txn: TransactionRef<'_>, delay: &mut Time| {
    txn.set_response(Response::Ok);
    *delay = *delay + Time::from_ns(10.0);
});

let initiator = TlmInitiator::new("cpu");
initiator.bind(&target);

let stimulus = Module::new("stimulus");
stimulus.thread("run", &[], move || {
    let mut txn = Transaction::write(0x10, vec![1, 2, 3, 4]);
    let mut delay = Time::ZERO;
    initiator.b_transport(&mut txn, &mut delay);
    Simulator::stop();
});
Simulator::run(Time::from_ns(100.0));
```

## 示例

```bash
cargo run --example hello         # 方法进程与时间戳
cargo run --example counter       # 时钟、复位、VCD 波形
cargo run --example tlm_lt        # TLM-2.0 阻塞传输
cargo run --example rtl_ports     # 端口、时序逻辑、FIFO
cargo run --example tlm1_analysis # TLM-1 analysis 与 quantum keeper
cargo run --example interop --features interop-example  # 与 C++ SystemC 模块互操作（LT/AT）
```

互操作示例的顶层入口仍然是 Rust 的 `main`，C++ 模型
[examples/interop/cpp_model.cpp](examples/interop/cpp_model.cpp) 由 `build.rs`
编译并链接进同一个二进制。双方按层次名绑定：`TlmInitiator::bind_external`、
`TlmTarget::bind_external`、`Signal::bind_external_port`、
`Port::bind_external_signal` 与 `Clock::bind_external_port`。

## 注意事项

- SystemC 内核状态是进程级全局的：一个进程只能完成一次完整仿真。请把每次仿真
  放在独立的集成测试文件或可执行程序中。
- 结构（信号、时钟、套接字、进程注册）必须在第一次 `Simulator::run` 之前建立。
- `sc_is_running()` 在 `sc_start` 返回后仍为 `true`，只有调用 `stop` 后才为 `false`。

## 链接

- 文档站：<https://akkaze.github.io/systemc-rs-docs/>
- 底层绑定：<https://crates.io/crates/systemc-sys>
- 源码：<https://github.com/akkaze/systemc-rs>

## 许可

MIT
