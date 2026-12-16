#![allow(
    non_camel_case_types,
    non_snake_case,
    non_upper_case_globals,
    unused_variables
)]
#![allow(clippy::module_inception)]
//! lslaNoe —— 版本化备份仓库的 Rust 实现。
//!
//! 本工程的模块结构、组件命名、职责边界与设计说明，均与原 Java 工程一一对应：
//! 原 Java 文件中的注释原文被完整保留在每个对应的 Rust 文件顶部，
//! 代码紧随其后，按相同的组件与设计实现。

pub mod API;
pub mod Infru;
pub mod applicationService;
pub mod domain;
pub mod error;
#[path = "lslaNoeApplication.rs"]
pub mod lslaNoeApplication;
