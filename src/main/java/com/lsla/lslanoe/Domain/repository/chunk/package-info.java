/* 包释意 :
    **chunk 机制的公共件** .
    它是 Repo 与 Version 共同依赖的一块 :
    Repo 取它的身份快照 , Version 借它登记引用 , File 借它落盘 ,
    三者都绕不开它 ;
    放在任一业务包内 , 另一方都得跨包依赖 , 于是形成环 .
    原话 : "如果有这两者都需要用到的工具类 , 那就整体放在 repository 包里面你自己分出来的包里面" .

    **包内的组件** :
        一 , **ChunkFiles** —— chunk 文件仓库的文件系统操作 .
            它是**无状态的静态工具** : 路径由调用方以参数给出 , 它自己不持有 .
        二 , **ChunkCacheSnapshot** —— 身份识别投票的稳定输入 .
            它是内存镜像在某一时刻的不可变拷贝 , 备份期间被各 File 并发只读 .
        三 , **ChunkRefWriter** —— 引用登记的出口 .
            它是一个**回调接口** , 使 Version 与 File 不必知道数据库的存在 ,
            只需把登记动作交出去 .
        四 , **ChunkHashes** —— 内容哈希的计算 .
        五 , **ChunkNaming** —— chunk 文件的命名规则 .
        六 , **FileRef** —— 一次备份中单个文件的引用产出 .

    **本包的边界** :
    1. **本包不认识版本与身份的业务语义** :
       "某个 chunk 是否还有版本需要"要问引用表 , 那是数据库一侧的事 , 归 Mapper .
    2. **本包不持有任何状态** :
       路径由调用方给出 , 快照由调用方取出 , 登记出口由调用方递入 .
    3. **本包不承担 chunk 的存活判定** :
       判定"哪些 chunk 已无人引用"归 Repo 的 cleanHeadlessChunk .
       原话 : "他的边界就是 清理无头chunk单靠其一个无法完成" .
*/
package com.lsla.lslanoe.Domain.repository.chunk;
