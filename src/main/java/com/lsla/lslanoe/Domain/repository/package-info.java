/* 包释意 :
    **repository 大包** .
    它是整个系统中"数据如何落库 , 又如何被读回来"这件事的所在 ,
    也是两个主业务对象 Repo 与 Version 的家 .
    原话 : "Repository作为一个大包 其 内部有 Repo , Version 这两个包 ,
            原来的repository 也就是操作数据库的抽象层现在叫做mapper即可" .

    **包内的三大块** :
        一 , **Mapper** —— 操作关系型数据库的抽象层 .
            "repository" 这个词已被用作本大包的名字 , 故这一层改称 mapper ,
            以免与包名同名 , 徒增分辨成本 .
            原话 : "原来的repository 也就是操作数据库的抽象层现在叫做mapper即可" .
        二 , **Repo** —— 核心业务对象之一 . 一个被备份目标在内存中的完整投影 .
        三 , **Version** —— 核心业务对象之一 . 某个版本的全貌 , 以及备份与还原 .

    **此外还有两块 , 为二者共同依赖** :
        **chunk/** —— chunk 机制的公共件 .
        Version 与 File 借它**存 chunk 字节与读回字节** ; Repo 不碰它 ;
        两者都绕不开它 ;
        放在任一业务包内 , 另一方都得跨包依赖 , 于是形成环 .
        原话 : "如果有这两者都需要用到的工具类 , 那就整体放在 repository 包里面你自己分出来的包里面" .

        **metainfo/** —— 版本元信息的构件 .
        File , FolderStructure , TargetTreeScanner ,
        以及它们各自的静态工具 ( 切点判定契约 , 文件身份生成 , 投票计票 ) ,
        都在这里 ;
        Version 的文件夹结构与文件 , 全部由这一包提供 .

    **本包的两条贯穿性纪律** :
        一 , **业务对象只持有"影射的数据" , 不持有没有必要的"管理者"** :
            被解散的 chunk 管理器与状态组件 ,
            其职责要么回到业务对象自身 , 要么化为无状态的静态工具 .
            **Repo 不再为 Version 编排任何业务动作** ;
            **删除不归业务对象** : 删版本与删仓库都是 Mapper 按 id 直接执行的 ,
            经操作层的用例驱动 ( removeVersion / removeRepo ) .
            **Repo 自身只做三件事** : init 认下目标 , maintPathStatus 维护路径状态 ,
            cleanHeadlessChunk 判定无头 chunk ;
            三件都只改内存 , 都不落库 , 也都不持有 Mapper .
            ( 上面原话里的 miantainSelfStatus 即今日的 maintPathStatus ——
              当年那个方法兼着落库 , 现在落库归操作层 , 名字也随之改准 . )
            原话 : "不需要chunkManager这些东西本质上 , Version和Repo内部只需要持有影射的数据即可 ,
                    不需要用什么 engine和 manager帮助其管理其数据 ,
                    如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" ;
                   "将Status还给repo吧" ;
                   "Repo内部不需要实现backUp接口 , repo的职责不再去负责backUp了 ,
                    其现在只负责 完成Repo初始化创建(创建阶段不进行备份) ,
                    和 维护自身状态(.miantainSelfStatus() . )" .
        二 , **每个接口都写明它是否处在竞写一致性问题上 ,
            以及它涉及的是哪一部分数据的原子性** :
            这是本包对每个业务对象的公共要求 ,
            详见各组件的"一致性"一节 .
            原话 : "我觉得整个项目每个 业务对象的 接口 注释都必须 明确一下 ,
                    那就是这些接口应该写明 是否存在竞写一致性问题 , 数据原子性 是 哪部分数据 ,
                    我认为这部分应该注解明白" .

    **本包第三条纪律 , 关于载入** :
        **同一个 Version 按用例分档载入 , 装多少由接口名显式声明** .
        Mapper 上不再有一个笼统的 get , 而是三个名字各自说明装了什么 :
        getVersionIdentity ( 只装身份 ) ,
        getVersionMetaInfo ( 再装结构与文件元信息 , 不含 chunk 顺序表 ) ,
        getVersionForRestore ( 装齐 , 含 chunk 顺序表 ) .
        三者返回的都是 Version ——**差别在装进来的数据量** ,
        目的是让"列一个版本"不必把它的内容也拖进内存 .
        装得不够时 , 需要更多数据的动作 ( 如 restoreTo ) 会当场失败 ,
        而不是拿一份残缺的实例静悄悄做错事 .
        **Repo 上同理 , 但只有两个入口** :
        getRepoForCleanChunk ( 装 表1 + chunk 仓库清单 ) 与
        getRepoForMaintainPathStatus ( 只装 targetPath + pathStatus ) ;
        其余入口 ( loadRepos ) 交出的 Repo 不带这些东西 ,
        在它上面调那两个动作会当场失败 .
        **写回也按用例分开** : save(repo) 写元数据 ,
        saveForCleanHeadLessChunk 剔无头 , saveForMaintPthSts 写路径状态 .

    **本包第四条纪律 , 关于实例化** :
        **Repo 与 Version 的实例只由 Mapper 产出** .
        二者的构造器是包级私有的 , 包外无从绕过 Mapper 造出它们 ;
        Mapper 上的静态工厂是新实例的唯一出口 ( newRepo / newRepoForCleanChunk /
        newVersion ) , 它们本身是 public static , 故任何包里的 Mapper 实现都调得到 .
        业务对象自身不管理别的组件的生死 ,
        **也不持有 Mapper** , 更不收临时注入的协作者 .
        原话 : "repo不可在内部管理其他对象的生命周期 ,
                其所有需要的组件的生命周期 在 其 被 mapper创建之初就决定好了 ,
                不需要其内部自行管理和管理其组件的生命周期" ;
               "repo和version都必须通过mapper组件来实例化" .
*/
package com.lsla.lslanoe.Domain.repository;
