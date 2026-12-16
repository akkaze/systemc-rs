//! 三级时序流水线：端口互连与每级一个时钟周期的延迟。

use systemc_rs::{Clock, Module, Port, Signal, Simulator, Time};

fn main() {
    let clock = Clock::new("clock", Time::from_ns(10.0));
    let source = Signal::<u32>::with_initial("source", 100);
    let s1 = Signal::<u32>::new("s1");
    let s2 = Signal::<u32>::new("s2");
    let result = Signal::<u32>::new("result");

    let stage = |name: &str, input: &Signal<u32>, output: &Signal<u32>| {
        let in_port = Port::<u32>::input(&format!("{name}_in"));
        in_port.bind(input);
        let out_port = Port::<u32>::output(&format!("{name}_out"));
        out_port.bind(output);

        let module = Module::new(name);
        module.method("pass", &[clock.posedge_event()], true, move || {
            out_port.write(in_port.read() + 1);
        });
        module
    };

    let _s1 = stage("stage1", &source, &s1);
    let _s2 = stage("stage2", &s1, &s2);
    let _s3 = stage("stage3", &s2, &result);

    Simulator::run(Time::from_ns(50.0));
    println!("result = {}", result.read());
}
