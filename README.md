# systemc-rs

English | [简体中文](README.zh-CN.md)

[![crates.io](https://img.shields.io/crates/v/systemc-rs.svg)](https://crates.io/crates/systemc-rs)
[![docs.rs](https://img.shields.io/docsrs/systemc-rs)](https://docs.rs/systemc-rs)
[![license](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

Safe, ergonomic Rust bindings for the [Accellera SystemC](https://github.com/accellera-official/systemc)
simulation kernel, built on top of [`systemc-sys`](https://crates.io/crates/systemc-sys).

Write hardware models with typed signals, clocks, events and module processes; let the
native C++ kernel handle scheduling, delta cycles and simulation time.

### Features

- `Time`: femtosecond integer time, unit conversion, arithmetic and `Display`
- `Signal<T>`: `bool`, `i32`, `u32`, `i64`, `u64`, `f32`, `f64`; initial values,
  edge events for `bool`
- `Clock`: period, duty cycle, start time, edge events
- `Module`: `SC_METHOD` / `SC_THREAD` registration from Rust closures, dynamic
  sensitivity, thread waiting (`wait`, `wait_event`, `wait_timeout`, `wait_delta`)
- `Event`: standalone user events with immediate/delayed notification
- `Simulator`: timed run, delta step, pause/stop, current time, delta count
- `TraceFile`: VCD tracing for signals and clocks
- `tlm`: TLM-2.0 generic payload, target/initiator sockets, `b_transport`,
  `nb_transport_fw/bw`, DMI, debug transport, payload reference counting
- `Port<T>`: `sc_in` / `sc_out` / `sc_inout` bound to typed signals
- `Fifo<T>`: blocking and non-blocking FIFO with peek and occupancy queries
- `Mutex` / `Semaphore`: SystemC synchronization primitives
- `wait_all` / `wait_any` (+ timeout variants): event and/or lists
- `Process` / `spawn_thread`: process handles (`suspend` / `resume` / `kill` / `reset`)
  and dynamic processes
- `Object`, `top_level_objects`, `find_object`: hierarchy introspection
- `report_info` / `report_warning` / `report_error` / `report_fatal`
- `AnalysisPort` / `AnalysisSubscriber`: TLM-1 analysis publish/subscribe
- `tlm::TlmFifo`, `tlm::QuantumKeeper`: TLM-1 channels and LT temporal decoupling
- Panic isolation: a panicking callback never unwinds through C++; the simulation is
  stopped instead

### Requirements

- Rust 1.70+
- C++17 compiler
- SystemC 2.3.x or 3.0.x (found via `SYSTEMC_HOME`, the vendored `third_party/systemc`
  submodule, or `pkg-config systemc`)

```toml
[dependencies]
systemc-rs = "0.3.0"
```

### Quick start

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

TLM-2.0 blocking transport:

```rust
use systemc_rs::tlm::{Response, TlmInitiator, TlmTarget, Transaction, TransactionRef};
use systemc_rs::{Module, Simulator, Time};

let target = TlmTarget::new("mem");
target.on_b_transport(|mut txn: TransactionRef<'_>, delay: &mut Time| {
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

### Examples

```bash
cargo run --example hello         # method process and time stamp
cargo run --example counter       # clock, reset, VCD tracing
cargo run --example tlm_lt        # TLM-2.0 blocking transport
cargo run --example rtl_ports     # ports, clocked logic, FIFO
cargo run --example tlm1_analysis # TLM-1 analysis and quantum keeper
cargo run --example interop --features interop-example  # interoperate with C++ SystemC modules (LT/AT)
```

The interop example keeps a Rust `main` as the top-level entry point and links the
C++ model in [examples/interop/cpp_model.cpp](examples/interop/cpp_model.cpp)
through `build.rs`. Bind by hierarchical name: `TlmInitiator::bind_external`,
`TlmTarget::bind_external`, `Signal::bind_external_port`,
`Port::bind_external_signal` and `Clock::bind_external_port`.

### Notes

- SystemC keeps global state: one full simulation per process. Put each simulation in
  its own integration test binary or executable.
- Structure (signals, clocks, sockets, process registration) must be created before the
  first `Simulator::run`.
- `sc_is_running()` stays `true` after `sc_start` returns; only `stop` clears it.

### Links

- Documentation: <https://akkaze.github.io/systemc-rs-docs/>
- Raw bindings: <https://crates.io/crates/systemc-sys>
- Source: <https://github.com/akkaze/systemc-rs>

### License

MIT
