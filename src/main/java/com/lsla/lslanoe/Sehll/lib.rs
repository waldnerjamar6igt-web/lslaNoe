#![allow(
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    unused_variables
)]

//! lslaNoe 内嵌 Shell 引擎独立验证与复用入口。
//!
//! 本文件只用于把 `mod.rs` 作为独立同进程库编译和测试：它依赖核心 crate `lslaNoe`，
//! 并把核心 `API` 模块重导出到本 crate 根部，使 `mod.rs` 及其子模块中的
//! `crate::API::...` 与直接挂载进核心 crate 时保持完全一致。
//!
//! 直接内嵌进核心 crate 时，只需在核心 `lib.rs` 挂载 `pub mod Sehll;`，
//! 核心已存在 `pub mod API;`，不需要把本文件编入核心。

pub use lslaNoe::API;

#[path = "mod.rs"]
mod sehllModule;

pub use sehllModule::*;
