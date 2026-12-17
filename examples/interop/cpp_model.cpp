/*
 * 互操作示例中的 C++ 侧模型，由 build.rs 编译并链接进 Rust 示例程序。
 *
 * - example_target：4 KiB 内存，TLM-2.0 目标套接字（支持 b_transport 与
 *   BEGIN_REQ/END_REQ + BEGIN_RESP 的 AT 响应），以及时钟驱动的 sc_out 端口；
 * - example_initiator：TLM-2.0 发起端套接字，在 20 ns 时向绑定的目标端写入
 *   4 字节并读回校验。
 *
 * 这两个类都是普通的 sc_module，Rust 侧通过层次名绑定参与仿真。
 * 接入自有 C++ 模型时，按同样方式导出工厂函数并链接进同一二进制即可，
 * 无需修改 systemc-sys 或 systemc-rs。
 */
#include <systemc>
#include <tlm>

#include "systemc_tlm_extension.hpp"

#include <algorithm>
#include <cstdint>
#include <vector>

namespace {

constexpr unsigned kMemorySize = 4096;

// Rust 扩展值的 C 布局镜像。key 由测试双方显式约定，不能从 C++ 类型推导。
struct example_rust_extension {
  uint32_t domain;
};

// 映射给 Rust 的 C 布局数据；它不是 C++ 扩展对象本身，因此不包含虚表指针。
struct example_native_extension_data {
  uint32_t domain;
};

// 真正的原生扩展：T::ID、clone() 和 copy_from() 都由 C++ 类型系统管理。
class example_native_extension
    : public tlm::tlm_extension<example_native_extension> {
 public:
  explicit example_native_extension(uint32_t value) : data{value} {}

  tlm::tlm_extension_base* clone() const override {
    return new example_native_extension(data.domain);
  }

  void copy_from(const tlm_extension_base& base) override {
    data = static_cast<const example_native_extension&>(base).data;
  }

  example_native_extension_data data;
};

class example_target : public sc_core::sc_module,
                       public tlm::tlm_fw_transport_if<> {
 public:
  tlm::tlm_target_socket<> target;
  sc_core::sc_in<bool> clk;
  sc_core::sc_out<uint32_t> value;

  explicit example_target(sc_core::sc_module_name name)
      : sc_core::sc_module(name),
        target("target"),
        clk("clk"),
        value("value"),
        // 用圆括号构造，避免 {kMemorySize, 0} 被当作 initializer_list
        // 而只得到两个元素。
        memory_(kMemorySize, 0) {
    target.bind(*this);
    SC_THREAD(run);
  }

 private:
  // SystemC 2.3.x 的 SC_THREAD 需要它定义 SC_CURRENT_USER_MODULE；
  // SystemC 3.x 中这是空宏，两种版本都能编译。
  SC_HAS_PROCESS(example_target);

  // 真实的存储器访问：成功时填充读数据并置 TLM_OK_RESPONSE。
  void access(tlm::tlm_generic_payload& txn) {
    sc_dt::uint64 address = txn.get_address();
    unsigned length = txn.get_data_length();
    uint8_t* data = txn.get_data_ptr();
    if (address + length > memory_.size()) {
      txn.set_response_status(tlm::TLM_ADDRESS_ERROR_RESPONSE);
      return;
    }
    if (txn.is_write()) {
      std::copy(data, data + length, memory_.begin() + address);
    } else if (txn.is_read()) {
      std::copy(memory_.begin() + address, memory_.begin() + address + length,
                data);
    } else {
      txn.set_response_status(tlm::TLM_COMMAND_ERROR_RESPONSE);
      return;
    }
    txn.set_response_status(tlm::TLM_OK_RESPONSE);

    // C++ 目标创建并持有原生扩展，Rust 发起端随后读取其映射视图。
    if (address == 0x20 && txn.is_write()) {
      auto* payload = reinterpret_cast<sysc_tlm_payload*>(&txn);
      auto* extension =
          sysc_shim::get_native_extension<example_native_extension>(payload);
      if (extension == nullptr) {
        extension = new example_native_extension(0x42);
        sysc_shim::set_native_extension(payload, extension);
      } else {
        extension->data.domain = 0x42;
      }
    }
  }

  void b_transport(tlm::tlm_generic_payload& txn,
                   sc_core::sc_time& delay) override {
    access(txn);
    delay += sc_core::sc_time(10, sc_core::SC_NS);
  }

  // AT：BEGIN_REQ 时完成访问并回 END_REQ，下一个时钟沿再发 BEGIN_RESP。
  tlm::tlm_sync_enum nb_transport_fw(tlm::tlm_generic_payload& txn,
                                     tlm::tlm_phase& phase,
                                     sc_core::sc_time& delay) override {
    if (phase == tlm::BEGIN_REQ) {
      access(txn);
      pending_ = &txn;
      phase = tlm::END_REQ;
      delay += sc_core::sc_time(1, sc_core::SC_NS);
      return tlm::TLM_UPDATED;
    }
    return tlm::TLM_ACCEPTED;
  }

  // DMI：把整块内存的直接访问权交给发起端，读写在区间内均允许。
  bool get_direct_mem_ptr(tlm::tlm_generic_payload& txn,
                          tlm::tlm_dmi& dmi) override {
    sc_dt::uint64 address = txn.get_address();
    unsigned length = txn.get_data_length();
    if (address + length > memory_.size()) {
      return false;
    }
    dmi.set_start_address(0);
    dmi.set_end_address(static_cast<sc_dt::uint64>(memory_.size() - 1));
    dmi.set_dmi_ptr(memory_.data());
    dmi.set_read_latency(sc_core::sc_time(10, sc_core::SC_NS));
    dmi.set_write_latency(sc_core::sc_time(10, sc_core::SC_NS));
    // allow_read()/allow_write() 会互相覆盖访问类型，读写都允许时用 allow_read_write()。
    dmi.allow_read_write();
    return true;
  }

  unsigned int transport_dbg(tlm::tlm_generic_payload& txn) override {
    sc_dt::uint64 address = txn.get_address();
    unsigned length = txn.get_data_length();
    if (address + length > memory_.size()) {
      return 0;
    }
    if (txn.is_write()) {
      std::copy(txn.get_data_ptr(), txn.get_data_ptr() + length,
                memory_.begin() + address);
    } else if (txn.is_read()) {
      std::copy(memory_.begin() + address, memory_.begin() + address + length,
                txn.get_data_ptr());
    }
    return length;
  }

  void run() {
    uint32_t counter = 0;
    while (true) {
      sc_core::wait(clk.posedge_event());
      value.write(++counter);
      if (pending_ != nullptr) {
        tlm::tlm_generic_payload* txn = pending_;
        pending_ = nullptr;
        tlm::tlm_phase phase = tlm::BEGIN_RESP;
        sc_core::sc_time delay = sc_core::SC_ZERO_TIME;
        target->nb_transport_bw(*txn, phase, delay);
      }
    }
  }

  std::vector<uint8_t> memory_;
  tlm::tlm_generic_payload* pending_ = nullptr;
};

class example_initiator : public sc_core::sc_module,
                          public tlm::tlm_bw_transport_if<> {
 public:
  tlm::tlm_initiator_socket<> initiator;

  explicit example_initiator(sc_core::sc_module_name name)
      : sc_core::sc_module(name), initiator("initiator") {
    // 发起端套接字的后向接口必须自己绑定，否则与目标套接字 bind 时
    // SystemC 会报告 "sc_export instance has no interface"。
    initiator.bind(*this);
    SC_THREAD(run);
  }

  int failures() const { return failures_; }

 private:
  SC_HAS_PROCESS(example_initiator);

  // 目标端回送的响应；此示例只用阻塞传输，直接接受即可。
  tlm::tlm_sync_enum nb_transport_bw(tlm::tlm_generic_payload&,
                                     tlm::tlm_phase&,
                                     sc_core::sc_time&) override {
    return tlm::TLM_ACCEPTED;
  }

  void invalidate_direct_mem_ptr(sc_dt::uint64, sc_dt::uint64) override {}

  void run() {
    sc_core::wait(sc_core::sc_time(20, sc_core::SC_NS));

    uint8_t write_data[4] = {0xaa, 0xbb, 0xcc, 0xdd};
    tlm::tlm_generic_payload txn;
    sc_core::sc_time delay = sc_core::SC_ZERO_TIME;
    txn.set_command(tlm::TLM_WRITE_COMMAND);
    txn.set_address(0x40);
    txn.set_data_ptr(write_data);
    txn.set_data_length(4);
    txn.set_streaming_width(4);
    txn.set_byte_enable_ptr(nullptr);
    txn.set_dmi_allowed(false);
    txn.set_response_status(tlm::TLM_INCOMPLETE_RESPONSE);

    initiator->b_transport(txn, delay);
    if (txn.get_response_status() != tlm::TLM_OK_RESPONSE) {
      ++failures_;
      return;
    }

    uint8_t read_data[4] = {0, 0, 0, 0};
    txn.set_command(tlm::TLM_READ_COMMAND);
    txn.set_data_ptr(read_data);
    txn.set_response_status(tlm::TLM_INCOMPLETE_RESPONSE);
    initiator->b_transport(txn, delay);
    for (int i = 0; i < 4; ++i) {
      if (read_data[i] != write_data[i]) {
        ++failures_;
        return;
      }
    }
  }

  int failures_ = 0;
};

}  // namespace

extern "C" {

void* sysc_example_target_new(const char* name) {
  return new example_target(name);
}

void* sysc_example_initiator_new(const char* name) {
  return new example_initiator(name);
}

int sysc_example_initiator_failures(const void* model) {
  return static_cast<const example_initiator*>(model)->failures();
}

// 以下适配函数验证 TLM 扩展 ABI 与 Rust 映射。
int sysc_example_rust_extension_domain(const sysc_tlm_payload* payload,
                                       uint32_t key) {
  const auto* extension = static_cast<const example_rust_extension*>(
      sysc_tlm_payload_extension_get(payload, key));
  return extension == nullptr ? -1 : static_cast<int>(extension->domain);
}

int sysc_example_native_extension_assign(sysc_tlm_payload* payload,
                                         uint32_t domain) {
  if (payload == nullptr) {
    return 0;
  }
  auto* extension =
      sysc_shim::get_native_extension<example_native_extension>(payload);
  if (extension != nullptr) {
    extension->data.domain = domain;
    return 1;
  }
  sysc_shim::set_native_extension(payload,
                                  new example_native_extension(domain));
  return 1;
}

int sysc_example_native_extension_domain(const sysc_tlm_payload* payload) {
  const auto* extension =
      sysc_shim::get_native_extension<example_native_extension>(payload);
  return extension == nullptr ? -1 : static_cast<int>(extension->data.domain);
}

void* sysc_example_native_extension_data(const sysc_tlm_payload* payload) {
  auto* extension =
      sysc_shim::get_native_extension<example_native_extension>(payload);
  return extension == nullptr ? nullptr : &extension->data;
}

sysc_tlm_payload* sysc_example_payload_deep_copy_new(
    const sysc_tlm_payload* source) {
  if (source == nullptr) {
    return nullptr;
  }
  auto* copy = new tlm::tlm_generic_payload();
  copy->deep_copy_from(*sysc_shim::as_generic_payload(source));
  return reinterpret_cast<sysc_tlm_payload*>(copy);
}

void sysc_example_payload_deep_copy_from(
    sysc_tlm_payload* destination, const sysc_tlm_payload* source) {
  sysc_shim::as_generic_payload(destination)
      ->deep_copy_from(*sysc_shim::as_generic_payload(source));
}

}  // extern "C"
