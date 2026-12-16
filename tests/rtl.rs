//! RTL 能力测试：端口、FIFO、同步原语、事件组合、动态进程与层次查询。

use systemc_rs::{
    find_object, report_info, spawn_thread, top_level_objects, wait, wait_all, Clock, Event, Fifo,
    Module, Mutex, Port, Process, Semaphore, Signal, Simulator, Time,
};

#[test]
fn rtl_ports_fifo_sync_and_processes() {
    let source = Signal::<u32>::with_initial("source", 41);
    let result = Signal::<u32>::new("result");
    let clock = Clock::new("clock", Time::from_ns(10.0));

    let input = Port::<u32>::input("input");
    input.bind(&source);
    let output = Port::<u32>::output("output");
    output.bind(&result);

    // 通道与同步原语属于结构，必须在仿真开始前创建。
    let fifo = Fifo::<u32>::new("fifo", 2);
    let mutex = Mutex::new("mutex");
    let semaphore = Semaphore::new("semaphore", 1);

    let logic = Module::new("logic");
    logic.method("increment", &[clock.posedge_event()], true, move || {
        output.write(input.read() + 1);
    });

    let stimulus = Module::new("stimulus");
    stimulus.thread("run", &[], move || {
        // FIFO：阻塞与非阻塞读写、peek、容量查询
        fifo.write(10);
        fifo.write(20);
        // FIFO 的可读计数在 update 阶段刷新。
        wait(Time::from_ns(1.0));
        assert_eq!(fifo.num_available(), 2);
        assert_eq!(fifo.num_free(), 0);
        assert_eq!(fifo.peek(), 10);
        assert_eq!(fifo.read(), 10);
        assert_eq!(fifo.nb_read(), Some(20));
        assert_eq!(fifo.nb_read(), None);
        assert!(fifo.nb_write(30));
        wait(Time::from_ns(1.0));
        assert_eq!(fifo.nb_peek(), Some(30));
        assert_eq!(fifo.nb_read(), Some(30));

        // 同步原语
        mutex.lock();
        assert!(!mutex.trylock());
        mutex.unlock();
        assert!(mutex.trylock());
        mutex.unlock();

        semaphore.wait();
        assert_eq!(semaphore.value(), 0);
        semaphore.post();
        assert!(semaphore.trywait());
        semaphore.post();

        // 事件组合
        let first = Event::new("first");
        let second = Event::new("second");
        first.notify();
        second.notify();
        wait_all(&[first, second]);

        // 动态进程与进程句柄
        let child = spawn_thread("child", || {});
        assert!(child.name().contains("child"));
        child.kill();
        assert!(!Process::current().name().is_empty());

        wait(Time::from_ns(25.0));
        Simulator::stop();
    });

    Simulator::run(Time::from_ns(50.0));

    assert_eq!(result.read(), 42);
    assert!(!top_level_objects().is_empty());
    assert!(find_object("logic").is_some());
    report_info("rtl-test", "RTL coverage test finished");
}
