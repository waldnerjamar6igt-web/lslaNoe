/* 包释意 :
    **Repo 的业务包** .
    它是 repo 这个逻辑语义空间里 , 以 Repo 为中心的那一半 .
    原话 : "Repo包 下面有Repo这个 重点业务对象(将Status还给repo吧) ,
            其余的你自己分包" .

    **包内的组件** :
        一 , **Repo** —— **本包的重点业务对象** .
            它是"一个被备份的目标"的内存投影 , 是整个 repo 全部数据的影射 .
            它发起业务动作 , 协调各子组件 , 并守住边界 ;
            它自身不执行备份 , 删除 , 还原的实际动作 ,
            那些交给 Version .
            **它现在直接持有备份窗口 , 直接持有 chunk 内存镜像 , 直接持有自己的状态** ,
            原先那些"管理者"组件都已解散 .
            原话 : "不需要chunkManager这些东西本质上 , Version和Repo内部只需要持有影射的数据即可 ,
                    不需要用什么 engine和 manager帮助其管理其数据" ;
                   "将Status还给repo吧" .
        二 , **Enum/RepoStatusChange** —— 路径可达状态的变化情况 .
            它是 Repo.maintainSelfStatus() 的返回值类型 .
        三 , **BackupPathUnreachableException** —— 备份目标路径不可达异常 .
        四 , **util/** —— Repo 专属的静态工具 .

    **本包的边界** :
    本包只描述"一个仓库是什么 , 以及它能做什么" ,
    不决定一个版本内部由什么构成 , 那是 Version 包的事 .
*/
package com.lsla.lslanoe.Domain.repository.Repo;
