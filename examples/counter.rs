//! 带时钟、复位与 VCD 追踪的计数器模型。

use systemc_rs::{Clock, Module, Signal, Simulator, Time, TraceFile};

fn main() {
    let clock = Clock::new("clock", Time::from_ns(10.0));
    let reset = Signal::<bool>::with_initial("reset", true);
    let enable = Signal::<bool>::with_initial("enable", true);
    let count = Signal::<u32>::new("count");

    let counter = Module::new("counter");
    counter.method("increment", &[clock.posedge_event()], true, {
        let reset = reset.clone();
        let enable = enable.clone();
        let count = count.clone();
        move || {
            if reset.read() {
                count.write(0);
            } else if enable.read() {
                count.write(count.read().wrapping_add(1));
                println!("@{} count = {}", Simulator::time_stamp(), count.read());
            }
        }
    });

    let trace = TraceFile::new("counter");
    trace.trace_clock(&clock, "clock");
    trace.trace(&reset, "reset");
    trace.trace(&enable, "enable");
    trace.trace(&count, "count");

    // 前 25ns 处于复位状态。
    Simulator::run(Time::from_ns(25.0));
    reset.write(false);
    Simulator::run(Time::from_ns(100.0));

    println!(
        "final count = {} at {}",
        count.read(),
        Simulator::time_stamp()
    );
}
