/* 包释意 :
    **Version 专属的静态工具** .
    它们都是**无状态的** : 只持有常量与静态方法 ,
    不需要被谁构造 , 谁持有 , 谁传递 .
    原话 : "如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" ;
           "version也是同理" .

    **包内的组件** :
        一 , **ChunkBoundaryDetector** —— 切点判定契约 .
            滚动哈希算法可替换 , 本包只定契约 .
        二 , **VoteCounter** —— 投票过程中的计票 .
            它是单次投票的局部对象 , 由调用线程独占 , 不跨线程共享 .
        三 , **FileIdGenerator** —— 文件身份的生成 .
            依"当前时刻 + 相对路径"编码 , 无须向数据库取号 .

    **本包的边界** :
    本包只服务于 Version 内部 ;
    Repo 与 Version 共同需要的工具 , 归 common 包 .
*/
package com.lsla.lslanoe.Domain.repository.Version.util;
