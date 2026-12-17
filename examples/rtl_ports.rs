//! RTL 示例：端口互连 + 时钟驱动的方法进程 + FIFO 缓冲。

use systemc_rs::{wait, Clock, Fifo, Module, Port, Signal, Simulator, Time};

fn main() {
    let source = Signal::<u32>::with_initial("source", 41);
    let result = Signal::<u32>::new("result");
    let clock = Clock::new("clock", Time::from_ns(10.0));

    let input = Port::<u32>::input("input");
    input.bind(&source);
    let output = Port::<u32>::output("output");
    output.bind(&result);

    let logic = Module::new("logic");
    logic.method("increment", &[clock.posedge_event()], true, move || {
        output.write(input.read() + 1);
    });

    let fifo = Fifo::<u32>::new("fifo", 4);
    let stimulus = Module::new("stimulus");
    stimulus.thread("run", &[], move || {
        fifo.write(1);
        fifo.write(2);
        wait(Time::from_ns(1.0));
        println!(
            "fifo: available = {}, head = {}",
            fifo.num_available(),
            fifo.peek()
        );
        println!("fifo: read = {}", fifo.read());
        Simulator::stop();
    });

    Simulator::run(Time::from_ns(30.0));
    println!("result = {}", result.read());
}
