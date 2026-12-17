//! 可选过程宏的端到端测试。

use systemc_rs::{sc_module, Clock, Signal, Simulator, Time};

struct Counter {
    clk: Clock,
    rst: Signal<bool>,
    value: Signal<u32>,
}

#[sc_module]
impl Counter {
    #[sc_ctor]
    fn new() -> Self {
        Self {
            clk: Clock::new("macro_clock", Time::from_ns(10.0)),
            rst: Signal::with_initial("macro_reset", false),
            value: Signal::new("macro_count"),
        }
    }

    #[cthread(clk.pos())]
    #[reset(rst, high)]
    fn run(&self) {
        if self.rst.read() {
            self.value.write(0);
        } else {
            self.value.write(self.value.read().wrapping_add(1));
        }
    }
}

#[test]
fn generated_cthread_obeys_clock_and_reset() {
    let counter = Counter::new();
    // 初始复位无效时，初始化不能额外执行一次计数。
    Simulator::run_delta();
    assert_eq!(counter.value.read(), 0);

    // 激活复位后再保持 25ns，验证初始化和激活沿两条路径。
    counter.rst.write(true);
    Simulator::run_delta();
    Simulator::run_delta();
    assert_eq!(counter.value.read(), 0);
    Simulator::run(Time::from_ns(25.0));
    counter.rst.write(false);
    Simulator::run(Time::from_ns(100.0));
    assert_eq!(counter.value.read(), 10);

    // 再次拉高复位，激活沿应直接触发同一个生成进程。
    counter.rst.write(true);
    Simulator::run_delta();
    Simulator::run_delta();
    assert_eq!(counter.value.read(), 0);
    Simulator::stop();
}
