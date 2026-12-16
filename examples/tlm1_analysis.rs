//! TLM-1 示例：analysis 发布/订阅与 quantum keeper 时间解耦。

use systemc_rs::tlm::QuantumKeeper;
use systemc_rs::{AnalysisPort, AnalysisSubscriber, Module, Simulator, Time};

fn main() {
    let analysis = AnalysisPort::<u32>::new("analysis");
    let subscriber = AnalysisSubscriber::<u32>::new(|value| {
        println!("subscriber received {value} at {}", Simulator::time_stamp());
    });
    analysis.bind(&subscriber);

    let keeper = QuantumKeeper::new();
    keeper.set_global_quantum(Time::from_ns(100.0));

    let stimulus = Module::new("stimulus");
    stimulus.thread("run", &[], move || {
        keeper.reset();
        for value in 0..3 {
            analysis.write(value);
            keeper.inc(Time::from_ns(10.0));
        }
        println!("local time before sync = {}", keeper.local_time());
        keeper.sync();
        Simulator::stop();
    });

    Simulator::run(Time::from_ns(50.0));
}
