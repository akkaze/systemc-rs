//! 与 C++ SystemC 模块互操作：
//!
//! * Rust 发起端 → C++ 目标套接字（LT `b_transport`、AT `nb_transport_fw/bw`）；
//! * C++ 发起端 → Rust 目标端（C++ 侧自校验）；
//! * 时钟与信号绑定到 C++ 模块的端口。

use std::cell::RefCell;
use std::ffi::{c_char, c_void, CString};
use std::rc::Rc;

use systemc_rs::tlm::{
    Dmi, NativeExtension, Phase, QuantumKeeper, Response, Sync, TlmInitiator, TlmTarget,
    Transaction, TransactionRef,
};
use systemc_rs::{wait, BindStatus, Clock, Signal, Simulator, Time};
use systemc_sys as ffi;

// 由 build.rs 编译的 examples/interop/cpp_model.cpp 提供。
extern "C" {
    fn sysc_example_target_new(name: *const c_char) -> *mut c_void;
    fn sysc_example_initiator_new(name: *const c_char) -> *mut c_void;
    fn sysc_example_initiator_failures(model: *const c_void) -> i32;
    fn sysc_example_native_extension_data(payload: *const ffi::sysc_tlm_payload) -> *mut c_void;
}

fn cstr(value: &str) -> CString {
    CString::new(value).unwrap()
}

#[repr(C)]
struct NativeSecurity {
    domain: u32,
}

// C++ 适配器返回 example_native_extension_data 的借用指针，布局与此处一致。
unsafe impl NativeExtension for NativeSecurity {
    unsafe fn get(payload: *const ffi::sysc_tlm_payload) -> *mut Self {
        sysc_example_native_extension_data(payload) as *mut Self
    }
}

#[test]
fn rust_and_cpp_modules_interoperate() {
    // ---- C++ 侧：示例目标模型与示例发起端模型 ----
    let target_name = cstr("cpp_mem");
    let cpp_target = unsafe { sysc_example_target_new(target_name.as_ptr()) };
    assert!(!cpp_target.is_null(), "C++ 目标模型创建失败");

    let initiator_name = cstr("cpp_cpu");
    let cpp_initiator = unsafe { sysc_example_initiator_new(initiator_name.as_ptr()) };
    assert!(!cpp_initiator.is_null(), "C++ 发起端模型创建失败");

    // ---- 信号/时钟绑定到 C++ 端口 ----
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

    // ---- Rust 发起端 → C++ 目标 ----
    let initiator = TlmInitiator::new("rust_cpu");
    assert_eq!(initiator.bind_external("cpp_mem.target"), BindStatus::Ok);
    assert_eq!(
        initiator.bind_external("cpp_mem.clk"),
        BindStatus::WrongKind
    );

    // ---- C++ 发起端 → Rust 目标 ----
    let memory = Rc::new(RefCell::new(vec![0u8; 256]));
    let received = Rc::new(RefCell::new(0usize));
    let target = TlmTarget::new("rust_mem");
    target.on_b_transport({
        let memory = memory.clone();
        let received = received.clone();
        move |mut txn: TransactionRef<'_>, delay: &mut Time| {
            let address = txn.address() as usize;
            let length = txn.data().len();
            if txn.command() == systemc_rs::tlm::Command::Write {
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

    let phases = Rc::new(RefCell::new(Vec::new()));
    initiator.on_nb_transport_bw({
        let phases = phases.clone();
        move |_txn: TransactionRef<'_>, phase: &mut Phase, _delay: &mut Time| {
            phases.borrow_mut().push(*phase);
            Sync::Accepted
        }
    });

    let driver = systemc_rs::Module::new("driver");
    driver.thread("run", &[], {
        let phases = phases.clone();
        move || {
            // LT：写入后读回
            let mut txn = Transaction::write(0x20, vec![0xde, 0xad, 0xbe, 0xef]);
            let mut delay = Time::ZERO;
            initiator.b_transport(&mut txn, &mut delay);
            assert_eq!(txn.response(), Response::Ok);
            assert_eq!(delay, Time::from_ns(10.0));
            // C++ 目标附加原生扩展；Rust 读取并直接修改其 C 布局数据。
            assert_eq!(
                txn.native_extension::<NativeSecurity>().unwrap().domain,
                0x42
            );
            txn.native_extension_mut::<NativeSecurity>().unwrap().domain = 0x43;
            assert_eq!(
                txn.native_extension::<NativeSecurity>().unwrap().domain,
                0x43
            );

            let mut read = Transaction::read(0x20, 4);
            let mut read_delay = Time::ZERO;
            initiator.b_transport(&mut read, &mut read_delay);
            assert_eq!(read.response(), Response::Ok);
            assert_eq!(read.data(), &[0xde, 0xad, 0xbe, 0xef]);

            // DMI：取得 C++ 目标端的直接访问指针并绕过 b_transport 写入
            let mut dmi_txn = Transaction::read(0x30, 4);
            let mut dmi = Dmi::default();
            assert!(initiator.get_direct_mem_ptr(&mut dmi_txn, &mut dmi));
            assert!(dmi.read_allowed && dmi.write_allowed);
            unsafe {
                let payload = [0x11u8, 0x22, 0x33, 0x44];
                std::ptr::copy_nonoverlapping(payload.as_ptr(), dmi.pointer.add(0x30), 4);
            }
            let mut dmi_check = Transaction::read(0x30, 4);
            let mut dmi_delay = Time::ZERO;
            initiator.b_transport(&mut dmi_check, &mut dmi_delay);
            assert_eq!(dmi_check.data(), &[0x11, 0x22, 0x33, 0x44]);

            // debug transport：不推进仿真时间直接读取 C++ 目标端内存
            let mut debug = Transaction::read(0x30, 4);
            assert_eq!(initiator.transport_dbg(&mut debug), 4);
            assert_eq!(debug.data(), &[0x11, 0x22, 0x33, 0x44]);

            // quantum keeper：把多次 LT 传输的延迟累加后再同步
            let keeper = QuantumKeeper::new();
            keeper.set_global_quantum(Time::from_ns(200.0));
            keeper.reset();
            for index in 0..4u64 {
                let mut batch = Transaction::write(0x100 + index * 4, vec![index as u8; 4]);
                let mut batch_delay = Time::ZERO;
                initiator.b_transport(&mut batch, &mut batch_delay);
                assert_eq!(batch.response(), Response::Ok);
                keeper.inc(batch_delay);
            }
            assert_eq!(keeper.local_time(), Time::from_ns(40.0));
            keeper.sync();

            let mut kept = Transaction::read(0x100, 4);
            let mut kept_delay = Time::ZERO;
            initiator.b_transport(&mut kept, &mut kept_delay);
            assert_eq!(kept.data(), &[0, 0, 0, 0]);

            // AT：C++ 目标接受请求后在下一个时钟沿回送 BEGIN_RESP
            let mut at_txn = Transaction::read(0x20, 4);
            let mut phase = Phase::BeginReq;
            let mut at_delay = Time::ZERO;
            let sync = initiator.nb_transport_fw(&mut at_txn, &mut phase, &mut at_delay);
            assert_eq!(sync, Sync::Updated);
            assert_eq!(phase, Phase::EndReq);

            wait(Time::from_ns(35.0));

            assert!(
                phases.borrow().contains(&Phase::BeginResp),
                "未收到 C++ 目标的 BEGIN_RESP：{:?}",
                phases.borrow()
            );
            // 按 TLM-2.0 语义，读数据在 BEGIN_RESP 之后才有效。
            assert_eq!(at_txn.response(), Response::Ok);
            assert_eq!(at_txn.data(), &[0xde, 0xad, 0xbe, 0xef]);
            // C++ 模块在时钟上升沿递增其输出端口
            assert!(cpp_value.read() > 0, "C++ 输出端口未驱动绑定的信号");

            Simulator::stop();
        }
    });

    Simulator::run(Time::from_ns(80.0));

    let failures = unsafe { sysc_example_initiator_failures(cpp_initiator) };
    assert_eq!(failures, 0, "C++ 发起端对 Rust 目标端的读写校验失败");
    assert!(*received.borrow() >= 2, "Rust 目标端未收到 C++ 的事务");
    assert_eq!(memory.borrow()[0x40..0x44], [0xaa, 0xbb, 0xcc, 0xdd]);
}
