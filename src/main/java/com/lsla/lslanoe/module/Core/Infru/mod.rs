// 包释意 :
//    **基础设施层（Core::Infru）** .
//    收口与外部运行环境直接交互、但不承载业务判断的组件 :
//        一 , **system/** —— 计算机系统底层交互 :
//             appPaths XDG / FHS 运行目录解析 、 logging 日志输出 、
//             pathUtil 路径语义 、 posix 权限与属主 、 time 时刻 ;
//        二 , **hash/** —— SHA-256 内容哈希工具 ( chunk 内容寻址与差异比较的底层算法 ) ;
//        三 , **mapper/** —— 持久化接口 domain.mapper 的 SQLite 持久化实现 .
//
//    **边界** :
//    本包不认识业务编排 ; 不改变锁 、 事务边界与业务规则 ;
//    领域对象仍可直接依赖 system 工具 , 持久化接口仍留在 domain.mapper 并由本包实现 .

pub mod hash;
pub mod mapper;
pub mod system;
