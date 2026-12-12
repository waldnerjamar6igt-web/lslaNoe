/* 包释意 :
    **Version 的内部结构子包** .
    它承载"一个版本的全貌" , 以及 File 自身的备份机制 ,
    是 Version 的内部零件 , 而非独立的主业务对象 .
    原话 : "file 和 folderStruction 则是 Version的子组建" .

    **包内的组件** :
        一 , **FolderStructure** —— 文件夹结构的内存投影 ,
            逐层承载各目录自身的属性与子节点 .
            原话 : "folderStruction 同理" ;
                   "every Node is a symbol of each folder , node have the folder's meta data" .
        二 , **File** —— 单个文件在某个版本中的内存投影 ,
            同时是**备份动作的执行单元** :
            切分与投票是它自身的静态方法 , 不需要任何外部部件 .
            原话 : "切分和投票的机制可以做成File的静态函数方法" .
        三 , **ChunkBoundaryDetector** —— 切点判定契约 .
            滚动哈希算法可替换 , 本包只定契约 .
        四 , **VoteCounter** —— 投票过程中的计票 .
            它是单次投票的局部对象 , 由调用线程独占 , 不跨线程共享 .
        五 , **FileIdGenerator** —— 文件身份的生成 .
            依"当前时刻 + 相对路径"编码 , 无须向数据库取号 .

    **本包的边界** :
    本包只描述"一个版本由什么构成 , 以及构成它的零件如何工作" ,
    不决定版本的生命周期 , 也不决定 chunk 的存废 .
    前者归 VersionEngine , 后者归 chunkManager .
*/package com.lsla.lslanoe.Domain.Repo.version;
