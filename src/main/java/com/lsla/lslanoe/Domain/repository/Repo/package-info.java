/* 包释意 :
    **Repo 的业务包** .
    它是 repo 这个逻辑语义空间里 , 以 Repo 为中心的那一半 .
    原话 : "Repo包 下面有Repo这个 重点业务对象(将Status还给repo吧) ,
            其余的你自己分包" .

    **包内的组件** :
        一 , **Repo** —— **本包的重点业务对象** .
            它是"一个被备份的目标"的内存投影 , 是整个 repo 全部数据的影射 .
            **它的职责限于三件事** :
            完成 Repo 的初始化创建 , 维护自身状态 , 伪删除自身 ;
            另加一项 chunk 仓库维护 .
            备份 , 还原 , 删版本的实际动作 ,
            那些交给 Version .
            **它直接持有 chunk 内存镜像 , 直接持有自己的状态** ,
            原先那些"管理者"组件都已解散 ;
            备份窗口的概念也随本轮一并删除 .
            原话 : "不需要chunkManager这些东西本质上 , Version和Repo内部只需要持有影射的数据即可 ,
                    不需要用什么 engine和 manager帮助其管理其数据" ;
                   "将Status还给repo吧" ;
                   "Repo内部不需要实现backUp接口 , repo的职责不再去负责backUp了 ,
                    其现在只负责 完成Repo初始化创建(创建阶段不进行备份) ,
                    和 维护自身状态(.miantainSelfStatus() . ) ; 以及伪删除自身" .
        二 , **Enum/RepoStatusChange** —— 路径可达状态的变化情况 .
            它是 Repo.maintainSelfStatus() 的返回值类型 .
        三 , **util/** —— Repo 专属的静态工具 .

    **BackupPathUnreachableException 已迁出本包** :
    它是"备份目标路径不可达"异常 ,
    而备份已归 Version 自己 , 故它自 Repo/ 迁至 repository 根包 ,
    使 version 包能够引用它而不产生包间的环 .

    **本包的边界** :
    本包只描述"一个仓库是什么 , 以及它能做什么" ,
    不决定一个版本内部由什么构成 , 那是 Version 包的事 .
*/
package com.lsla.lslanoe.Domain.repository.Repo;
