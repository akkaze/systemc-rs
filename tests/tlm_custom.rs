//! 自定义 TLM 协议：独立 payload/phase 的 LT 与 AT 端到端测试。

use systemc_rs::tlm::{
    CustomPhase, CustomProtocol, CustomTlmInitiator, CustomTlmTarget, CustomTransaction, Sync,
};
use systemc_rs::{Module, Simulator, Time};

struct SecureBus;

impl CustomProtocol for SecureBus {
    const ID: u32 = 0x53454355;
}

const BEGIN_SECURE_REQ: CustomPhase = CustomPhase::new(1);
const END_SECURE_REQ: CustomPhase = CustomPhase::new(2);

#[test]
fn custom_protocol_lt_and_at() {
    let target = CustomTlmTarget::<SecureBus>::new("secure_target");

    target.on_b_transport(|mut txn, delay| {
        assert_eq!(txn.address(), 0x40);
        assert_eq!(txn.metadata(), 0x9);
        assert_eq!(txn.data(), &[1, 2, 3, 4]);
        for byte in txn.data_mut() {
            *byte = byte.wrapping_add(1);
        }
        *delay = *delay + Time::from_ns(3.0);
    });

    target.on_nb_transport_fw(|txn, phase, delay| {
        assert_eq!(txn.address(), 0x80);
        assert_eq!(txn.metadata(), 0xa);
        assert_eq!(txn.data(), &[5, 6]);
        assert_eq!(*phase, BEGIN_SECURE_REQ);
        *phase = END_SECURE_REQ;
        *delay = *delay + Time::from_ns(2.0);
        Sync::Updated
    });

    let initiator = CustomTlmInitiator::<SecureBus>::new("secure_initiator");
    initiator.bind(&target);

    let stimulus = Module::new("stimulus");
    stimulus.thread("run", &[], move || {
        let mut blocking = CustomTransaction::with_data(0x40, vec![1, 2, 3, 4]);
        blocking.set_metadata(0x9);
        let mut delay = Time::ZERO;
        initiator.b_transport(&mut blocking, &mut delay);
        assert_eq!(blocking.data(), &[2, 3, 4, 5]);
        assert_eq!(delay, Time::from_ns(3.0));

        let mut nonblocking = CustomTransaction::with_data(0x80, vec![5, 6]);
        nonblocking.set_metadata(0xa);
        let mut phase = BEGIN_SECURE_REQ;
        let mut delay = Time::ZERO;
        let sync = initiator.nb_transport_fw(&mut nonblocking, &mut phase, &mut delay);
        assert_eq!(sync, Sync::Updated);
        assert_eq!(phase, END_SECURE_REQ);
        assert_eq!(delay, Time::from_ns(2.0));

        Simulator::stop();
    });

    Simulator::run(Time::from_ns(10.0));
}
