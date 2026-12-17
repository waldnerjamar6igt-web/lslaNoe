// 包释意 :
//    **计算机系统底层组件** .
//    本包收口对操作系统与运行环境的直接依赖 ,
//    不承载业务规则 , 也不依赖业务编排 :
//        **appPaths**  —— XDG / FHS 运行目录解析 ( 软件本体与持久化数据分离 ) ;
//        **logging**   —— 层级日志初始化、作用域上下文与 console/file 输出 ;
//        **pathUtil**  —— 路径语义与 temp/<versionId> 临时目录 ;
//        **posix**     —— POSIX 权限位 、 属主属组与系统元数据查询 ;
//        **time**      —— 时刻类型 、 系统时钟与本地时间格式化 .

pub mod appPaths;
pub mod logging;
pub mod pathUtil;
pub mod posix;
pub mod time;

#[cfg(test)]
#[path = "appPathsTest.rs"]
mod appPathsTest;
