#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]
use std::fs;

use lslaNoe::lslaNoeApplication::lslaNoeApplication;

/* 职责实现 :
    验证应用入口可被调用而不 panic（对应原 SpringBootTest 的 contextLoads）；
    测试通过 LSLA_* 覆盖路径把数据库与临时目录隔离到系统临时目录。
*/
#[test]
fn contextLoads() {
    let root =
        std::env::temp_dir().join(format!("lslaNoe-application-test-{}", std::process::id()));
    unsafe {
        std::env::set_var("LSLA_DATA_DIR", root.join("data"));
        std::env::set_var("LSLA_CONFIG_DIR", root.join("config"));
        std::env::set_var("LSLA_STATE_DIR", root.join("state"));
        std::env::set_var("LSLA_CACHE_DIR", root.join("cache"));
    }

    let code = lslaNoeApplication::run(&[]);
    assert_eq!(code, 0);
    let _ = fs::remove_dir_all(&root);
}
