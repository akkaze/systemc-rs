//! FIFO 生产者/消费者：生产快于消费时形成背压。

use systemc_rs::{wait, Fifo, Module, Simulator, Time};

fn main() {
    let fifo = Fifo::<u32>::new("fifo", 2);

    let producer = Module::new("producer");
    producer.thread("run", &[], {
        let fifo = fifo.clone();
        move || {
            for value in 0..5 {
                fifo.write(value); // 满了就阻塞
                println!("{:>6}: produce {value}", Simulator::time_stamp());
                wait(Time::from_ns(1.0));
            }
        }
    });

    let consumer = Module::new("consumer");
    consumer.thread("run", &[], move || {
        for _ in 0..5 {
            let value = fifo.read(); // 空了就阻塞
            println!("{:>6}: consume {value}", Simulator::time_stamp());
            wait(Time::from_ns(3.0));
        }
        Simulator::stop();
    });

    Simulator::run(Time::from_ns(50.0));
}
