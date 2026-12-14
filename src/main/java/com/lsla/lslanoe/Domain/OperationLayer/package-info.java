/* 包释意 :
    **抽象操作层** .
    它是"一次业务操作"的归属者 : 把一个触发 , 变成一个确定的动作序列 ,
    并在其间**取锁 , 还锁 , 划定事务边界 , 调用下面两个数据库抽象层** .

    **它为何必须单独成层** :
    原先"取锁 + 编排 + 调库 + 事务"这件事无处安放 .
    上层的组件只回答"什么时候做" ( 用户下令 , 定时器到点 ) ;
    业务对象只回答"这一步在语义上意味着什么" ( 备份一个版本 , 还原它 , 删它 ) ;
    数据库抽象层只回答"数据怎么写进去 , 怎么读出来" .
    三者之间那句"**按这个顺序做这几步 , 并且在此期间独占这个 repo**" ,
    此前没有任何一处负责 —— 本包就是那一处 .
    原话 : "该软件的一致性问题我之后会设计 门锁机制来和数据库层面的乐观锁来保证" .

    **分层示意** :
        引擎 / 组件 ( AutoMaintenance 下的 AutoRepoBackUper 与 AutoRepoMaintainer ,
                      RepoManageEngine )   —— 只管"何时做" , 不管"怎么做"
            │
            ▼
        **OperationLayer**  —— ① 取锁还锁 ② 编排动作序列 ③ 调用下面的抽象层
            │
            ├──▶ Mapper          —— repo 行与 version 行的读写
            ├──▶ ChunkManager    —— chunk 内容本身的读写
            └──▶ LockManager     —— 取锁与还锁
            │
            ▼
        业务对象 ( Repo , Version )  —— 只管"这一步的语义" ;
                                      它们**不持有** Mapper , 也不收临时注入的协作者

    **本包当前已实现七个用例** :
    generateRepo / backUpRepo / restoreVersionTo / removeVersion / removeRepo /
    cleanHeadlessChunk / maintainRepoPathStatus .
    **用例八 ( 版本对比 ) 不在本包** : 它不写库 ,
    故归 QueryLayer.cmpVersionDiff —— 一个纯读的用例不该长在"改"的这层上 .
    **门锁尚未接入** : 七个流程都不取锁 , LockManager 仍只有形状没有实现 ;
    事务只包在 generateRepo 与 backUpRepo 两处 .

    **本包的边界** :
    1. **不做业务判定** : "这个 repo 该不该备份" , "这个路径通不通" ,
       归上层组件与业务对象 ; 本层只按既定语义把动作串起来 .
    2. **不实现数据读写** : 一切落库动作经 Mapper 与 ChunkManager ,
       本层自己不写一行 SQL , 也不碰 chunk 字节 .
    3. **不决定自己何时被调用** : 触发器 ( 命令行 , 定时器 ) 归上层组件 .
    4. **不是业务对象的所有者** : 本层从不缓存 Repo 或 Version 的实例 ;
       每个用例自己在开头装载、用完即弃 ,
       落库则交给 Mapper 上对应的 save* 接口 .
    5. **不替业务对象决定要不要落库** : 业务对象只改内存 ( 如 Repo 的
       pathStatus 与无头 chunk 台账 ) , "写回"是本层下一步的事 .
*/
package com.lsla.lslanoe.Domain.OperationLayer;
