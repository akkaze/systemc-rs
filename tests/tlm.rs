//! TLM-2.0 端到端测试：阻塞传输、debug transport 与 DMI。
//!
//! 一个测试文件对应一个测试进程，只做一次完整仿真。

use std::cell::RefCell;
use std::rc::Rc;
use std::slice;

use systemc_rs::tlm::{
    Command, Dmi, Response, TlmInitiator, TlmTarget, Transaction, TransactionRef,
};
use systemc_rs::{Module, Simulator, Time};

#[derive(Clone, Debug, PartialEq, Eq)]
struct BurstExtension {
    beats: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct SecurityExtension {
    domain: u32,
}

#[test]
fn tlm_lt_dbg_and_dmi() {
    let memory = Rc::new(RefCell::new(vec![0u8; 256]));

    let target = TlmTarget::new("mem");

    target.on_b_transport({
        let memory = memory.clone();
        move |mut txn: TransactionRef<'_>, delay: &mut Time| {
            let start = txn.address() as usize;
            let length = txn.data_length();
            if txn.command() == Command::Write && txn.address() == 0x10 {
                assert_eq!(txn.extension::<BurstExtension>().unwrap().beats, 4);
                assert_eq!(txn.extension::<SecurityExtension>().unwrap().domain, 7);
                txn.extension_mut::<BurstExtension>().unwrap().beats = 8;
            }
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
            *delay = *delay + Time::from_ns(5.0);
        }
    });

    target.on_transport_dbg({
        let memory = memory.clone();
        move |mut txn: TransactionRef<'_>| {
            let start = txn.address() as usize;
            let length = txn.data_length();
            let mut memory = memory.borrow_mut();
            if start + length > memory.len() {
                return 0;
            }
            match txn.command() {
                Command::Write => memory[start..start + length].copy_from_slice(txn.data()),
                Command::Read => txn
                    .data_mut()
                    .copy_from_slice(&memory[start..start + length]),
                Command::Ignore => {}
            }
            length as u32
        }
    });

    target.on_get_direct_mem_ptr({
        let memory = memory.clone();
        move |_txn: TransactionRef<'_>, dmi: &mut Dmi| {
            let mut memory = memory.borrow_mut();
            *dmi = Dmi {
                start_address: 0,
                end_address: (memory.len() - 1) as u64,
                pointer: memory.as_mut_ptr(),
                read_allowed: true,
                write_allowed: true,
                read_latency: Time::from_ns(1.0),
                write_latency: Time::from_ns(1.0),
            };
            true
        }
    });

    let initiator = TlmInitiator::new("cpu");
    initiator.bind(&target);

    let stimulus = Module::new("stimulus");
    stimulus.thread("run", &[], move || {
        // 阻塞写，同时携带两种独立扩展
        let mut write = Transaction::write(0x10, vec![1, 2, 3, 4]);
        write.set_extension(BurstExtension { beats: 4 });
        write.set_extension(SecurityExtension { domain: 7 });
        let mut delay = Time::ZERO;
        initiator.b_transport(&mut write, &mut delay);
        assert_eq!(write.response(), Response::Ok);
        assert_eq!(delay, Time::from_ns(5.0));
        assert_eq!(write.extension::<BurstExtension>().unwrap().beats, 8);
        assert!(write.remove_extension::<SecurityExtension>());
        assert!(!write.remove_extension::<SecurityExtension>());
        assert!(write.extension::<SecurityExtension>().is_none());

        // 阻塞读
        let mut read = Transaction::read(0x10, 4);
        let mut delay = Time::ZERO;
        initiator.b_transport(&mut read, &mut delay);
        assert_eq!(read.data(), &[1, 2, 3, 4]);

        // 越界访问
        let mut bad = Transaction::read(0xf0, 0x20);
        let mut delay = Time::ZERO;
        initiator.b_transport(&mut bad, &mut delay);
        assert_eq!(bad.response(), Response::AddressError);

        // debug transport
        let mut dbg = Transaction::write(0x20, vec![9, 9]);
        assert_eq!(initiator.transport_dbg(&mut dbg), 2);

        // DMI
        let mut request = Transaction::read(0, 1);
        let mut dmi = Dmi::default();
        assert!(initiator.get_direct_mem_ptr(&mut request, &mut dmi));
        assert!(dmi.write_allowed);
        let direct = unsafe { slice::from_raw_parts_mut(dmi.pointer, 256) };
        direct[0x20] = 7;
        assert_eq!(direct[0x20], 7);

        Simulator::stop();
    });

    Simulator::run(Time::from_ns(10.0));

    assert_eq!(memory.borrow()[0x10..0x14], [1, 2, 3, 4]);
    assert_eq!(memory.borrow()[0x20], 7);
}
