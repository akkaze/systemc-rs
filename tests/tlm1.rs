//! TLM-1 与时间解耦测试：TlmFifo、analysis、quantum keeper。

use std::cell::RefCell;
use std::rc::Rc;

use systemc_rs::tlm::{QuantumKeeper, TlmFifo};
use systemc_rs::{wait, AnalysisPort, AnalysisSubscriber, Module, Simulator, Time};

#[test]
fn tlm1_fifo_analysis_and_quantum() {
    let analysis = AnalysisPort::<u32>::new("analysis");
    let received = Rc::new(RefCell::new(Vec::new()));
    let subscriber = AnalysisSubscriber::<u32>::new({
        let received = received.clone();
        move |value| received.borrow_mut().push(value)
    });
    analysis.bind(&subscriber);

    let keeper = QuantumKeeper::new();
    keeper.set_global_quantum(Time::from_ns(100.0));

    let fifo = TlmFifo::<u32>::new("tlm_fifo", 4);

    let stimulus = Module::new("stimulus");
    stimulus.thread("run", &[], move || {
        fifo.put(1);
        fifo.put(2);
        wait(Time::from_ns(1.0));
        assert_eq!(fifo.num_available(), 2);
        assert_eq!(fifo.peek(), 1);
        assert_eq!(fifo.get(), 1);
        assert_eq!(fifo.nb_get(), Some(2));
        assert_eq!(fifo.nb_get(), None);
        assert!(fifo.nb_put(3));
        wait(Time::from_ns(1.0));
        assert_eq!(fifo.nb_peek(), Some(3));

        analysis.write(42);
        analysis.write(43);

        keeper.reset();
        keeper.inc(Time::from_ns(10.0));
        assert_eq!(keeper.local_time(), Time::from_ns(10.0));
        keeper.sync();
        assert_eq!(keeper.local_time(), Time::ZERO);

        Simulator::stop();
    });

    Simulator::run(Time::from_ns(50.0));

    assert_eq!(*received.borrow(), vec![42, 43]);
}
