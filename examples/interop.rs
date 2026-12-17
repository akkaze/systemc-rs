//! 顶层入口是 Rust 的互操作示例：Rust 主程序创建并驱动一个既有的
//! C++ SystemC 模型（`examples/interop/cpp_model.cpp`，由 build.rs 编译
//! 并链接进本程序），覆盖：
//!
//! * Rust 信号/时钟 → C++ 模块的 `sc_in` / `sc_out` 端口；
//! * Rust 发起端 → C++ 目标端：LT `b_transport`、AT `nb_transport_fw/bw`；
//! * DMI：从 C++ 目标端取得直接访问指针，绕过传输接口读写内存；
//! * debug transport：调用 C++ 目标端的 `transport_dbg`；
//! * quantum keeper：把多次 LT 传输的延迟累加在一个量子内再同步；
//! * C++ 发起端 → Rust 目标端：C++ 侧在 20 ns 发起读写并自校验。
//!
//! 运行方式：
//!
//! ```text
//! cargo run --example interop
//! ```

use std::cell::RefCell;
use std::ffi::{c_char, c_void, CString};
use std::rc::Rc;

use systemc_rs::tlm::{
    Command, Dmi, Phase, QuantumKeeper, Response, Sync, TlmInitiator, TlmTarget, Transaction,
    TransactionRef,
};
use systemc_rs::{wait, BindStatus, Clock, Module, Signal, Simulator, Time};

// 由 examples/interop/cpp_model.cpp 导出的工厂函数。
extern "C" {
    fn sysc_example_target_new(name: *const c_char) -> *mut c_void;
    fn sysc_example_initiator_new(name: *const c_char) -> *mut c_void;
    fn sysc_example_initiator_failures(model: *const c_void) -> i32;
}

fn cstr(value: &str) -> CString {
    CString::new(value).unwrap()
}

fn main() {
    // ---- 1. 创建 C++ 模型（与 Rust 对象一样在 elaboration 阶段创建）----
    let target_name = cstr("cpp_mem");
    let cpp_target = unsafe { sysc_example_target_new(target_name.as_ptr()) };
    let initiator_name = cstr("cpp_cpu");
    let cpp_initiator = unsafe { sysc_example_initiator_new(initiator_name.as_ptr()) };
    assert!(!cpp_target.is_null() && !cpp_initiator.is_null());

    // ---- 2. Rust 时钟/信号绑定到 C++ 模块端口 ----
    let clock = Clock::new("clk", Time::from_ns(10.0));
    let cpp_value = Signal::<u32>::new("cpp_value");
    assert_eq!(clock.bind_external_port("cpp_mem.clk"), BindStatus::Ok);
    assert_eq!(
        cpp_value.bind_external_port("cpp_mem.value"),
        BindStatus::Ok
    );
    assert_eq!(
        cpp_value.bind_external_port("cpp_mem.missing"),
        BindStatus::NotFound
    );
    assert_eq!(
        clock.bind_external_port("cpp_mem.value"),
        BindStatus::WrongKind
    );
    println!("[rust] 时钟/信号已绑定到 cpp_mem.clk / cpp_mem.value");

    // ---- 3. Rust 发起端 → C++ 目标端 ----
    let initiator = TlmInitiator::new("rust_cpu");
    assert_eq!(initiator.bind_external("cpp_mem.target"), BindStatus::Ok);
    println!("[rust] rust_cpu.initiator -> cpp_mem.target 绑定完成");

    // ---- 4. C++ 发起端 → Rust 目标端 ----
    let memory = Rc::new(RefCell::new(vec![0u8; 256]));
    let received = Rc::new(RefCell::new(0usize));
    let target = TlmTarget::new("rust_mem");
    target.on_b_transport({
        let memory = memory.clone();
        let received = received.clone();
        move |mut txn: TransactionRef<'_>, delay: &mut Time| {
            let address = txn.address() as usize;
            let length = txn.data().len();
            if txn.command() == Command::Write {
                memory.borrow_mut()[address..address + length].copy_from_slice(txn.data());
            } else {
                txn.data_mut()
                    .copy_from_slice(&memory.borrow()[address..address + length]);
            }
            txn.set_response(Response::Ok);
            *delay = *delay + Time::from_ns(5.0);
            *received.borrow_mut() += 1;
        }
    });
    assert_eq!(target.bind_external("cpp_cpu.initiator"), BindStatus::Ok);
    println!("[rust] cpp_cpu.initiator -> rust_mem.target 绑定完成");

    let phases = Rc::new(RefCell::new(Vec::new()));
    initiator.on_nb_transport_bw({
        let phases = phases.clone();
        move |_txn: TransactionRef<'_>, phase: &mut Phase, _delay: &mut Time| {
            phases.borrow_mut().push(*phase);
            Sync::Accepted
        }
    });

    // ---- 5. Rust 进程驱动传输，C++ 模型在同一仿真中运行 ----
    let driver = Module::new("driver");
    driver.thread("run", &[], {
        let phases = phases.clone();
        move || {
            // LT：写入 4 字节后读回。
            let mut write = Transaction::write(0x20, vec![0xde, 0xad, 0xbe, 0xef]);
            let mut delay = Time::ZERO;
            initiator.b_transport(&mut write, &mut delay);
            assert_eq!(write.response(), Response::Ok);
            assert_eq!(delay, Time::from_ns(10.0));
            println!("[rust] LT 写入 cpp_mem @0x20 完成，延迟 {:?}", delay);

            let mut read = Transaction::read(0x20, 4);
            let mut read_delay = Time::ZERO;
            initiator.b_transport(&mut read, &mut read_delay);
            assert_eq!(read.response(), Response::Ok);
            assert_eq!(read.data(), &[0xde, 0xad, 0xbe, 0xef]);
            println!("[rust] LT 读回 {:02x?}", read.data());

            // DMI：向 C++ 目标端申请直接访问区间，绕过 b_transport 写内存。
            let mut dmi_txn = Transaction::read(0x30, 4);
            let mut dmi = Dmi::default();
            assert!(initiator.get_direct_mem_ptr(&mut dmi_txn, &mut dmi));
            assert!(dmi.read_allowed && dmi.write_allowed);
            println!(
                "[rust] DMI 区间 {:#x}..={:#x}，延迟 {:?}",
                dmi.start_address, dmi.end_address, dmi.read_latency
            );
            unsafe {
                let payload = [0x11u8, 0x22, 0x33, 0x44];
                std::ptr::copy_nonoverlapping(payload.as_ptr(), dmi.pointer.add(0x30), 4);
            }

            let mut dmi_check = Transaction::read(0x30, 4);
            let mut dmi_delay = Time::ZERO;
            initiator.b_transport(&mut dmi_check, &mut dmi_delay);
            assert_eq!(dmi_check.data(), &[0x11, 0x22, 0x33, 0x44]);
            println!("[rust] DMI 直接写入后读回 {:02x?}", dmi_check.data());

            // debug transport：不推进仿真时间，直接访问 C++ 目标端内存。
            let mut dbg = Transaction::read(0x30, 4);
            let transferred = initiator.transport_dbg(&mut dbg);
            assert_eq!(transferred, 4);
            assert_eq!(dbg.data(), &[0x11, 0x22, 0x33, 0x44]);
            println!(
                "[rust] transport_dbg 读取 {} 字节 {:02x?}",
                transferred,
                dbg.data()
            );

            // quantum keeper：把 4 次 LT 写入的延迟累加后再同步。
            let keeper = QuantumKeeper::new();
            keeper.set_global_quantum(Time::from_ns(200.0));
            keeper.reset();
            for index in 0..4u64 {
                let mut txn = Transaction::write(0x100 + index * 4, vec![index as u8; 4]);
                let mut delay = Time::ZERO;
                initiator.b_transport(&mut txn, &mut delay);
                assert_eq!(txn.response(), Response::Ok);
                keeper.inc(delay);
            }
            println!("[rust] quantum keeper 本地偏移 {:?}", keeper.local_time());
            keeper.sync();

            let mut kept = Transaction::read(0x100, 4);
            let mut kept_delay = Time::ZERO;
            initiator.b_transport(&mut kept, &mut kept_delay);
            assert_eq!(kept.data(), &[0, 0, 0, 0]);
            println!("[rust] quantum keeper 批次读回 {:02x?}", kept.data());

            // AT：C++ 目标端接受请求后，在下一个时钟沿回送 BEGIN_RESP。
            let mut at = Transaction::read(0x20, 4);
            let mut phase = Phase::BeginReq;
            let mut at_delay = Time::ZERO;
            let sync = initiator.nb_transport_fw(&mut at, &mut phase, &mut at_delay);
            assert_eq!(sync, Sync::Updated);
            assert_eq!(phase, Phase::EndReq);
            println!("[rust] AT BEGIN_REQ -> END_REQ，等待 BEGIN_RESP");

            wait(Time::from_ns(35.0));

            assert!(
                phases.borrow().contains(&Phase::BeginResp),
                "未收到 C++ 目标端的 BEGIN_RESP：{:?}",
                phases.borrow()
            );
            assert_eq!(at.response(), Response::Ok);
            assert_eq!(at.data(), &[0xde, 0xad, 0xbe, 0xef]);
            println!(
                "[rust] AT 收到 {:?}，读回 {:02x?}",
                phases.borrow(),
                at.data()
            );

            // C++ 模块在时钟上升沿递增其输出端口，值经 sc_signal 传回 Rust。
            println!("[rust] cpp_mem.value = {}", cpp_value.read());
            assert!(cpp_value.read() > 0);

            Simulator::stop();
        }
    });

    Simulator::run(Time::from_ns(80.0));

    // ---- 6. 仿真后检查 C++ 发起端的自校验结果 ----
    let failures = unsafe { sysc_example_initiator_failures(cpp_initiator) };
    assert_eq!(failures, 0, "C++ 发起端对 Rust 目标端的读写校验失败");
    assert!(*received.borrow() >= 2, "Rust 目标端未收到 C++ 的事务");
    assert_eq!(memory.borrow()[0x40..0x44], [0xaa, 0xbb, 0xcc, 0xdd]);
    println!(
        "[rust] C++ 发起端完成 {} 次事务，rust_mem[0x40..0x44] = {:02x?}",
        received.borrow(),
        &memory.borrow()[0x40..0x44]
    );
    println!("[rust] 互操作示例结束");
}
