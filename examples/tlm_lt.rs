//! TLM-2.0 松散时序（LT）示例：Rust 目标端内存 + Rust 发起端读写。

use std::cell::RefCell;
use std::rc::Rc;

use systemc_rs::tlm::{Command, Response, TlmInitiator, TlmTarget, Transaction, TransactionRef};
use systemc_rs::{Module, Simulator, Time};

fn main() {
    let memory = Rc::new(RefCell::new(vec![0u8; 256]));

    let target = TlmTarget::new("mem");
    target.on_b_transport({
        let memory = memory.clone();
        move |mut txn: TransactionRef<'_>, delay: &mut Time| {
            let start = txn.address() as usize;
            let length = txn.data_length();
            let mut memory = memory.borrow_mut();
            if start + length > memory.len() {
                txn.set_response(Response::AddressError);
                return;
            }
            match txn.command() {
                Command::Write => memory[start..start + length].copy_from_slice(txn.data()),
                Command::Read => txn
                    .data_mut()
                    .copy_from_slice(&memory[start..start + length]),
                Command::Ignore => {}
            }
            txn.set_response(Response::Ok);
            *delay = *delay + Time::from_ns(10.0);
        }
    });

    let initiator = TlmInitiator::new("cpu");
    initiator.bind(&target);

    let stimulus = Module::new("stimulus");
    stimulus.thread("run", &[], move || {
        let mut write = Transaction::write(0x10, vec![0xde, 0xad, 0xbe, 0xef]);
        let mut delay = Time::ZERO;
        initiator.b_transport(&mut write, &mut delay);
        println!("write -> {:?}, delay = {delay}", write.response());

        let mut read = Transaction::read(0x10, 4);
        let mut delay = Time::ZERO;
        initiator.b_transport(&mut read, &mut delay);
        println!("read  -> {:02x?}, delay = {delay}", read.data());

        Simulator::stop();
    });

    Simulator::run(Time::from_ns(100.0));
}
