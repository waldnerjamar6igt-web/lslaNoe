/* 包释意 :
    **Version 的元信息子包** .
    它承载"一个版本的全貌" —— 那个版本里有哪些目录 , 有哪些文件 ,
    它们各自是什么样 , 各自的内容被切成了哪些 chunk .
    原话 : "file 和 folderStruction 这两个是version的子组件 ,
            其应该在 VersionMetaInfo这个包内" ;
           "file 和 folderStruction 则是 Version的子组建" ;
           "File 是 Repo的特定Version下 的 众多文件中的 单个 的 内存 实例 投影" .

    **包内的组件** :
        一 , **FolderStructure** —— 文件夹结构的内存投影 ,
            逐层承载各目录自身的属性与子节点 .
            原话 : "folderStruction : data struction is a tree , every Node is a symbol of each folder ,
                    node have the folder's meta data .
                    tree's struction and order are the folder's struction and order" .
        二 , **File** —— 单个文件在某个版本中的内存投影 ,
            同时是**备份动作的执行单元** :
            切分与投票是它自身的静态方法 , 不需要任何外部部件 .
            **它备份所需的资源以参数形式临时借入 , 自身不留存** :
            chunk 仓库路径 , 身份识别缓存快照 , 本次备份内的去重集合 ,
            以及引用登记的出口 ;
            备份一结束 , 它们便不再与本文件有关 .
            原话 : "切分和投票的机制可以做成File的静态函数方法" ;
                   "file。initBackUp()时写入chunk文件仓库 得依靠将这个组件的 引用层层传入 到file 里面作为临时引用 ,
                    然后才能写 , 并且去重也得依靠这个组件" .
        三 , **TargetTreeScanner** —— 目标树扫描 .
            它是一个**无状态的静态工具** , 产出本版本的文件夹结构与全部文件 ;
            它不切分 , 不投票 , 不写仓库 , 不碰数据库 ;
            它不对外暴露 , 外部只需调用 Version.backUp 这一个动作 .
            原话 : "version的fill 和 scan 接口都不需要对外界暴露 ,
                    其本质上就是工具静态函数 ,
                    甚至需要fill 这个函数 , 我认为 直接 version.backUp() 即可" .

    **为什么它们值得一个独立的包** :
    这两个类合起来构成"一个历史版本的全貌" ,
    而它们与 Version 本身是**不同的一层** :
    Version 是"一个版本" , 它是那个版本的**所有者** ;
    而 File 与 FolderStructure 是那个版本的**内容** , 是它的投影 .
    二者一同构成 Version 具备还原能力的原因 .
    把它们收在一处 , 便于一眼看清"一个版本由什么构成" ,
    也让 Version 本体不必与它的零件平铺在同一层 .

    **本包的边界** :
    本包只描述"一个版本的全貌由什么构成 , 以及构成它的零件如何工作" ,
    不决定版本的生命周期 , 不决定 chunk 的存废 .
    前者归 Mapper , 后者归 common/chunk .
*/
package com.lsla.lslanoe.Domain.repository.Version.VersionMetaInfo;
