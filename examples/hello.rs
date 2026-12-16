//! 最简 SystemC 模型：一个方法进程在指定时刻打印时间戳。

use systemc_rs::{Module, Simulator, Time};

fn main() {
    let hello = Module::new("helloworld");
    hello.method("say_hello", &[], false, || {
        println!(">>> {} - hello from Rust", Simulator::time_stamp());
    });

    Simulator::run(Time::from_ns(1.0));
    Simulator::stop();
}
