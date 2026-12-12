/* 包释意 :
    **Version 的业务包** .
    它是 repo 这个逻辑语义空间里 , 以 Version 为中心的那一半 .
    原话 : "Repository作为一个大包 其 内部有 Repo , Version 这两个包" ;
           "version也是同理" .

    **包内的组件** :
        一 , **Version** —— **本包的重点业务对象** .
            它是"某个 repo 之下 , 某个 versionId 所对应的那一个版本"
            的全部数据的所有者 ,
            即 repo 的历史版本数据的全部影射 .
            它执行备份 , 删除 , 还原的实际动作 ,
            并因其数据归属而承担一致性要求 .
            原话 : "version 这个对象 是 repo的历史版本数据的全部影射 ,
                    其职责是 完成初始化备份 , 形成历史版本 ,
                    并且删除自身版本的全部数据 , 还原历史版本到指定路径下面" .
        二 , **VersionMetaInfo/** —— Version 的元信息子包 .
            File 与 FolderStructure 收在此处 ,
            二者合起来构成"一个历史版本的全貌" .
            原话 : "file 和 folderStruction 这两个是version的子组件 ,
                    其应该在 VersionMetaInfo这个包内" .
        三 , **File** 与 **FolderStructure** —— Version 的内部结构 .
            二者合起来构成"一个历史版本的全貌" , 使 Version 具备还原能力 .
        四 , **Enum/VersionState** —— Version 的状态 .
        五 , **util/** —— Version 专属的静态工具 :
            切点判定契约 , 投票计票 , 文件身份生成 .

    **本包的边界** :
    本包只描述"一个版本由什么构成 , 以及构成它的零件如何工作" ,
    不决定 chunk 的存废 , 那归 common/chunk ;
    不决定仓库的存废 , 那归 Repo 包 ;
    **也不决定 Version 自己的生死** :
    它的生命周期归持久化层 ( Mapper ) 管 ,
    原先那个专门的 VersionEngine 组件 , 现已解散 .
    原话 : "versionEngine这个组件没有存在的必要 ,
            我认为在最新的设计和我们的一致性讨论下 ,
            version 实例 的生命周期 由 mapper进行负责即可" .
*/
package com.lsla.lslanoe.Domain.repository.Version;
