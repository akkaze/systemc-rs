//! 编译 `examples/interop/cpp_model.cpp`，让 Rust 示例程序可以直接链接
//! 一个既有的 C++ SystemC 模型。
//!
//! 只有在启用 `interop-example` feature 时才编译（示例与互操作测试都需要
//! 它）。作为依赖被下游项目使用、或 docs.rs 构建文档时不会启用该 feature，
//! 因此不会给使用者增加额外要求。

use std::env;

fn main() {
    println!("cargo:rerun-if-changed=examples/interop/cpp_model.cpp");
    println!("cargo:rerun-if-env-changed=DEP_SYSTEMC_INCLUDE");
    println!("cargo:rerun-if-env-changed=DEP_SYSTEMC_SHIM_INCLUDE");

    if env::var_os("CARGO_FEATURE_INTEROP_EXAMPLE").is_none() {
        return;
    }

    // systemc-sys 通过 links = "systemc" 暴露 SystemC 的头文件路径。
    let include = env::var("DEP_SYSTEMC_INCLUDE").expect(
        "systemc-rs: 启用 interop-example 需要配套的 systemc-sys 提供 \
         DEP_SYSTEMC_INCLUDE（请使用支持互操作元数据的版本）",
    );
    let shim_include = env::var("DEP_SYSTEMC_SHIM_INCLUDE").expect(
        "systemc-rs: 启用 interop-example 需要配套的 systemc-sys 提供 \
         DEP_SYSTEMC_SHIM_INCLUDE（请使用支持原生 TLM 扩展适配的版本）",
    );

    cc::Build::new()
        .cpp(true)
        .std("c++17")
        .warnings(false)
        .flag_if_supported("-w")
        // 与 systemc-sys 保持一致：预编译的 SystemC 2.x 与本 crate 的
        // C++17 会触发 API 版本检查，而两者 ABI 实际兼容。
        .define("SC_DISABLE_API_VERSION_CHECK", None)
        .include(include)
        .include(shim_include)
        .file("examples/interop/cpp_model.cpp")
        .compile("systemc_rs_interop_example");
}
