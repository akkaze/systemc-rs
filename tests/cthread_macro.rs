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

struct Worker {
    done: Signal<bool>,
}

#[sc_module]
impl Worker {
    #[sc_ctor]
    fn new() -> Self {
        Self {
            done: Signal::new("macro_worker_done"),
        }
    }

    #[thread]
    fn run(&self) {
        // 普通同步函数可以连续等待，不需要 async/await。
        systemc_rs::wait(Time::from_ns(5.0));
        systemc_rs::wait(Time::from_ns(5.0));
        self.done.write(true);
    }
}

#[test]
fn generated_processes_use_native_scheduling() {
    let counter = Counter::new();
    let worker = Worker::new();
    // 初始复位无效时，初始化不能额外执行一次计数。
    Simulator::run_delta();
    assert_eq!(counter.value.read(), 0);
    assert!(!worker.done.read());

    // 激活复位后再保持 25ns，验证初始化和激活沿两条路径。
    counter.rst.write(true);
    Simulator::run_delta();
    Simulator::run_delta();
    assert_eq!(counter.value.read(), 0);
    Simulator::run(Time::from_ns(25.0));
    assert!(worker.done.read());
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
