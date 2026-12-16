//! 端到端仿真测试。
//!
//! SystemC 内核是进程级单例，因此整个测试文件只运行一次仿真。

use std::cell::Cell;
use std::rc::Rc;

use systemc_rs::{Clock, Event, Module, Signal, Simulator, Time};

#[test]
fn counter_and_thread_share_one_simulation() {
    let clock = Clock::new("clock", Time::from_ns(10.0));
    let reset = Signal::<bool>::with_initial("reset", true);
    let count = Signal::<u32>::new("count");

    let counter = Module::new("counter");
    counter.method("increment", &[clock.posedge_event()], true, {
        let reset = reset.clone();
        let count = count.clone();
        move || {
            if reset.read() {
                count.write(0);
            } else {
                count.write(count.read().wrapping_add(1));
            }
        }
    });

    let wake = Event::new("wake");
    let fired = Rc::new(Cell::new(0u32));
    let logger = Module::new("logger");
    logger.thread("waiter", &[], {
        let fired = fired.clone();
        move || {
            systemc_rs::wait(Time::from_ns(10.0));
            fired.set(fired.get() + 1);
            wake.notify_delayed(Time::from_ns(5.0));
            systemc_rs::wait_event(wake);
            fired.set(fired.get() + 1);
        }
    });

    // 复位 25ns 后释放，再跑 100ns（10 个上升沿）。
    Simulator::run(Time::from_ns(25.0));
    reset.write(false);
    Simulator::run(Time::from_ns(100.0));

    assert_eq!(count.read(), 10);
    assert_eq!(fired.get(), 2);
    assert_eq!(Simulator::now(), Time::from_ns(125.0));
    assert!(Simulator::delta_count() > 0);
    Simulator::stop();
}
