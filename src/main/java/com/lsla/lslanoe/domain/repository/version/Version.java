package com.lsla.lslanoe.domain.repository.version;

import com.lsla.lslanoe.domain.repository.chunk.ChunkManager;
import com.lsla.lslanoe.domain.repository.metainfo.File;
import com.lsla.lslanoe.domain.repository.metainfo.FolderStructure;
import com.lsla.lslanoe.domain.repository.metainfo.TargetTreeScanner;

import java.nio.file.Path;
import java.time.Instant;
import java.util.Collections;
import java.util.List;
import java.util.Objects;

/* 组件释意 :
    Version 是 "repo 的逻辑语义空间内的两大主业务对象之一" , 与 Repo 同属一个语义空间 .
    原话 : "首先得设计 repo这个包 , 这个包就是整个 逻辑语义空间 ,
            里面组件主要包括repo和version , 这两个是很重要的业务对象" .

    **它是"某个 repo 之下 , 某个 versionId 所对应的那一个版本"的全部数据的所有者** :
    即该版本的文件夹结构 , 全部文件的基本数据 , 每个文件的 chunk 顺序表 ,
    该版本产生的身份识别标记 , 以及该版本的 chunk 引用标记 .
    原话 : "Version是 对应的repo里面versionId对应的 版本 的 所有数据
            (需要的chunk文件 , 其产生的身份识别标记 , 版本chunk引用标记 , chunkOrderList等)
            的全部所有者" .

    **它所影射的数据 , 具体是这五样** :
        一 , **该版本的 chunkHash-versionId 引用** ;
        二 , **该版本备份时产生的文件历史身份标识表** ( chunkHash-intnlFileId ) ;
        三 , **该版本本次备份产生的全部 chunk** ( 名义上 ; 实际上没有单独追踪它的必要 ) ;
        四 , **该版本的全部 File 与 FolderStructure** ;
        五 , **它自身的身份信息** ( versionId , generateTime 等 ) .
    原话 : "每个version 持有 其 该版本的 chunkHash-versionId引用 ,
            和 名以上自身备份时候产生的 文件历史身份标识表(chunkHash-intnlFileId) ,
            和自己由于本次备份产生的全部chunk(名义上,实际上完全没有追踪的必要性) ,
            以及其所有的 File 和 folderStruction" .
    **第三样"名义上持有 , 实际不追踪"** :
    同一 repo 下的不同版本共用同一批 chunk 行 , 去重决定了同一份内容
    在多个版本间只有一份 chunk ;
    故本版本对 chunk 的关系 , 表达为"引用"而非"拥有" .
    删掉本版本 , 释放的是它那一份引用 , 而 chunk 本身还在 ;
    它是否真的无人再要 , 那要问全表 , 不是本版本自己能回答的 .

    **它不持有 Mapper** :
    本类只改内存 ; 落库归编排方在拿到实例之后调 mapper.save(version) .
    故"实例怎么来的"是 Mapper 的事 , "实例怎么办"是它自己的事 .
    原话 : "mapper 不可以 被 repo 和 version 持有 , 也不可以被临时注入" .

    **它的生命周期 , 现由持久化层 ( Mapper ) 负责** :
    创建 , 装载 , 写回 , 三件事都是"数据进 , 数据出" ,
    没有一件需要另立一个组件 ;
    而另立组件的代价 , 是 Version 的引用要在好几个地方之间转手 ,
    反而把"谁持有 Version"这件事弄复杂 .
    本类不自行决定自己何时被造出 , 何时被销毁 ,
    它的构造器是包级私有的 , 包外代码只能经由 Mapper 取得本类的实例 .
    原话 : "versionEngine这个组件没有存在的必要 ,
            我认为在最新的设计和我们的一致性讨论下 ,
            version 实例 的生命周期 由 mapper进行负责即可" .

    **它同时是"目标树扫描"这件事的归属者** :
    扫描由静态工具 TargetTreeScanner 承担 , 它产出本版本的文件夹结构
    与全部尚未完成切分的 File .
    之所以收在 metainfo 包而非另立组件 , 是因为扫描的产物正是
    "一个版本的全貌" , 而那正是 metainfo 这个包的全部内容 ;
    且扫描结果只依赖目标树与 versionId , 不依赖任何实例状态 , 故它是静态方法 .
    **扫描与填充都不对外界暴露** :
    它们是"备份"这一步内部的工具 ,
    外部只需调用 backUp 这一个动作 , 便完成从扫描到入库的全过程 ,
    无须知道中间有哪几步 .
    原话 : "version的fill 和 scan 接口都不需要对外界暴露 ,
            其本质上就是工具静态函数 ,
            甚至需要fill 这个函数 , 我认为 直接 version.backUp() 即可" .
*/
/* 影射的数据 :
    一 , 自身的身份与产生时刻
        即本版本是谁的 , 它是哪一版 , 它是什么时候产生的 .
        它与所属的 repoId 共同标定本版本的归属 .

    二 , 该历史版本的全貌
        即这个版本里有哪些目录 , 每个目录什么样 , 有哪些文件 , 每个文件什么样 ,
        以及每个文件的内容被切成了哪些 chunk .
        承载它的两个子组件是 FolderStructure 与 File .

    三 , 本版本产生的身份识别标记
        即本版本的每个文件 , 经投票定出的内部身份 .
        它是本版本对历史文件身份的认定 , 归本版本所有 .

    四 , 本版本的 chunk 引用标记
        即本版本用到了哪些 chunk , 这个 chunk 又归属哪些内部文件身份 .
        它是一份**声明** , 而非 chunk 本身 .

    五 , 它的备份目标根路径
        即**它备份的是哪棵树** . 这条路径在版本创建时便已确定 , 随版本一同落库 .

    六 , **还原所需的 chunk 来源** . ( 它**不是**影射数据 , 只是还原的输入 )
        还原时 , 本类要据此把 chunk 读出来 , 拼回原文件 ;
        **但本类并不持有它** ——
        它是 **chunk 内容的读写端口** ( ChunkManager ) ,
        备份与还原时由调用方递入 ;
        而 chunk 字节本身存在**数据库**里 , 不在文件系统上 .
        原话 : "之前的设计是直接利用计算机文件系统储存chunk文件 ,
                我希望能改变这一方案 , 直接利用 sqlite 数据库储存和维护chunk文件" .

    **chunk 的内容不归本版本独占** :
    同一个 repo 下的不同 version 共用同一批 chunk 行 ,
    去重决定了同一份内容在多个版本间只有一份 chunk .
    故 chunk 的**内容**归整个 repo 所有 ,
    本版本只是通过自己的 chunk 引用标记 , 声明"我需要它们" ;
    删掉本版本时 , 也只是释放本版本对它们的那一份引用 ,
    而非删除它们 .

    关于 lazyLoad : 元信息的**权威副本在数据库** . Version 实例在未加载时是空壳(只有 id 与归属) ,
    经加载之后 , 内存中才持有上述文件夹结构与文件 , 且还原只依赖内存中的这份数据 .
    用户原话 : "metaData 应该是 在 不加载的时候 只是在 DB里面 , 加载的时候 同时在DB和 内存里面 ,
    还原依靠的是内存中的Version的 metaData , 文件结构 和 chunkHash顺序表" .
    **但"空壳"只存在于一次备份进行之中 , 而不会出现在数据库里** :
    备份中的那个版本 , 其内容在事务之内被一次性填满 ,
    事务提交之后 , 库里的版本便总是完整的 ;
    备份失败则整体回滚 , 库里不会留下半个版本 .
    原话 : "只要Version存在于数据库中 , 那么其一定是完整的 ,
            不可能出现幽灵Version , 到时候 会让 事务来实现这个 ,
            只要备份失败那么直接回滚 , 不需要留下幽灵Version" .
*/
/* 拥有的状态 :
    一 , **本类不再持有"是否已初始化"这一状态** .
        原先它靠一个状态位来回答"这个版本能不能还原" ,
        而现在这个问题不再成立 :
        **只要一个 Version 存在于数据库中 , 它就一定是完整的** ,
        不存在"半截的版本" , 也不存在"幽灵版本" .
        这条不变量由**事务**保证 :
        备份过程中的建记录 , 写引用 , 写元信息 ,
        全在一个事务之内 ; 备份失败则整体回滚 ,
        库里不会留下一个只有 id 而没有内容的版本 .
        原话 : "只要Version存在于数据库中 , 那么其一定是完整的 ,
                不可能出现幽灵Version , 到时候 会让 事务来实现这个 ,
                只要备份失败那么直接回滚 , 不需要留下幽灵Version" ;
               "Version也不需要 isWritable这个状态了" .
        连带取消的还有那个"是否允许写入"的自查 :
        备份的对象永远是一个刚刚建出来的新版本 ,
        不存在"对某个已完成的历史版本再备份一次"这种路径 ,
        故无须一个状态位去挡它 .
        依据 : "versionEngine不需要实现Version的只读 加载了 ,
                version也不需要拥有 只读的状态 , 其只要 初始化或者未初始化状态即可" .
    二 , **它自己的元信息** : 文件夹结构 , 全部文件 ,
        以及它们的 chunk 顺序表与内部身份 .
        这些在备份期间一次性定下 , 此后只读 .
*/
/* 职责和边界 :
    配合 Repo 的 chunk 行 , 利用 Version 自身的数据 , 将 repo的历史形态 还原到 指定路径下 .

    边界 :
    1. 只使用内存中已加载的元信息完成还原 , 还原过程中不回查数据库 .
    2. 只读自己 repo 的 chunk 行 , 只写输出目录 , 不触碰备份目标路径 .
    3. **本类不管理任何其他组件的生命周期** :
       备份与还原所需的 chunkManager 由调用方以参数递入 ,
       本类既不创建它 , 也不销毁它 , 更不替它决定生死 .
       **本类也不持有 Mapper** : 落库归编排方调 mapper.save(version) .
       注 : 原先这里还列着"身份快照" , 那份快照已删除 ;
       投票机制一并悬空 , 见 File.voteOutIntnlFileId 的说明 .
       原话 : "repo不可在内部管理其他对象的生命周期 ,
               其所有需要的组件的生命周期 在 其 被 mapper创建之初就决定好了 ,
               不需要其内部自行管理和管理其组件的生命周期" .
    4. **构造器是包级私有的** : 本类的实例只经由 Mapper 产出 ,
       包外代码无法自行造出一个 Version .
    5. 输出的实质动作由子组件完成 : 目录结构由 FolderStructure 输出 , 文件由 File 输出 ,
       本类只负责编排它们的先后次序 .
    6. **本类只读身份快照 , 绝对不改写它** .
       原话 : "我认为Version 和 file 这两个组件 的 职责 应该 改一下 ,
               就是他们都只能读缓存 , 绝对不应该让他们改写缓存" .
       故本类的 backUp 只**读取**那份身份快照 , 不改写它 ;
       而那份快照的定格与取用 , 都在编排方手上 , 不在任何业务对象身上 .
    7. **本类不持有 chunk 部件** . 备份期间所需的外部资源 ,
       一律由外部以参数传入 , 本类只是向下转交 , 自身不留存 ;
       切分与投票是 File 自身的机制 , 不经本类转交 .
       原话 : "version的 initBackUp接口, 直接需要 chunkFileSys作为 参数 ,
                 直接把 chunkFileSys这个子组件的引用传进去 , 让version可以对其进行调用" ;
                "在 file.initBackUp() 的实现中 提供多线程新增写入安全的 chunk新增去重机制" .
        **传入的是两样** : chunkManager 与身份识别缓存快照 ;
        去重集合由本类在本次备份之内建立 , 用完即弃 , 不跨备份存活 .
        **本类也不持有 chunk 相关的状态** :
        chunk 行归整个 repo 所有 .
    8. **本类不自行创建 Version** . 它的创建必须经由持久化层 ,
       因为 Version 的生命周期由持久化层统一管理 .
    9. **本类不自行删除自己** . 它的销毁随持久化层的写回与删除一并发生 .
    10. **扫描由静态工具 TargetTreeScanner 承担** ,
        产出本版本的文件夹结构与全部尚未完成切分的 File ,
        再由本类的 fill 把它们收进本版本 .
        扫描只读目标树 , 不写任何东西 ; 它不切分文件 , 不写 chunk 行 , 不改写缓存 ,
        不触碰数据库 . 这些是各 File 自身的职责 .
        **扫描与填充都不对外界暴露** :
        它们是备份这一步内部的工具 ,
        外部只需调用 backUp 这一个动作 , 便完成从扫描到入库的全过程 .
        原话 : "version的fill 和 scan 接口都不需要对外界暴露 ,
                其本质上就是工具静态函数" .
    11. **本类不写数据库** :
        本包内的本类不导入任何**项目内的**持久化组件类型 ,
        数据库的访问路径对本类不存在 , 而非"存在但不使用" .
        备份产生的数据由持久化层在保存时持久化 ,
        备份过程中的 chunk 字节与引用经**参数传入的 chunkManager** 交出去 ,
        本类自己不触碰数据库 .
        原话 : ".initBackUp()不做数据库的写入 , 将Version备份产生的数据
                (folderStruction , 所有files的基本信息 , 历史身份 , chunkHashOrderList)
                的持久化到数据库 由 unLoadVersion 实现" .
    12. **本类也不持有"是否已初始化"或"是否允许写入"的状态** :
        那两个状态位 , 连同 VersionState 那个枚举 , 一并取消了 .
        "库里是否存在一个半截的版本"这个问题 ,
        改由**事务**回答 , 而不是由本类自己记一个位 .
        原话 : "Version也不需要 isWritable这个状态了" .
    13. **本类不提供面向使用者的纯读查询** :
        版本的具体信息该由谁呈现 , 是查询侧的职责 ,
        由 QueryMapper + QueryService 承担 ;
        本类那些 getter 只是**为持久化层**而设 ,
        不是给外部看的窗口 .
        原话 : "目前还不需要查看Version的具体信息的纯读操作 ,
                后面如果用户需要的话 就让 查询引擎去实现即可" .
*/

public class Version {

    /* 组件释意 :
        一个 Version 实例装了多少数据 .
        **它不是业务状态 , 而是"这份实例装到什么程度"的标记** :
        同一个 Version , 按需载入不同的量 , 以防内存过载 ——
        列一个版本只需要身份 , 呈现它的内容需要元信息 ,
        而还原才需要全部 chunk 顺序表 .
        三档由浅入深 , 故以声明顺序比较深浅 .
    */
    public enum LoadScope {
        /* **刚被生成 , 等待备份** : 只有身份 + 备份要用的 chunk 侧装载
           ( 本版本的 chunk 引用清单 , 仓库级历史身份识别表 ) .
           结构 , 文件 , 一个都还没有 —— 它们由 initBackUp 产生 .
           它是**唯一可以备份**的档 : 已存在的历史版本不该被再备份一次 . */
        GENERATED,
        /* 只有身份 : versionId , repoId , generateTime , targetPath .
           用于列版本 , 判断存在 , 以及删除前确认目标 . */
        IDENTITY,
        /* 身份 + 文件夹结构 + 全部 File 的元信息 ( 相对路径 / 大小 / 时间 / 权限 / 属主属组 / 身份 ) ,
           **但不含 chunk 顺序表** —— 那一份才是真正占内存的大头 .
           用于呈现一个版本的内容 . */
        META_INFO,
        /* 全部 : 元信息 + 每个文件的 chunk 顺序表 .
           还原必须用它 , 因为还原要靠 chunk 顺序表把内容拼回去 . */
        CONTENT
    }

    /* 本版本所属的 Repo 的 id . 版本语义上是 Repo 的一部分 , 故需要持有归属 . */
    private final Long repoId;

    /* 本版本的 id . 由 Mapper 分配 . */
    private final Long versionId;

    /* 本版本的产生时间 . 第一域查看版本具体信息要显示该字段 . */
    private final Instant generateTime;

    /* 本版本的备份目标根路径 . 备份时据此扫描目标树 , 还原时不用 .
       它在 Version 创建时就被写入 , 因为一个版本所备份的内容 ,
       自其诞生起就是确定的 , 不该等到备份那一刻才去查 .
       依据 : "versionEngine.generateVersion(repoId) 不只是分配了versionId ,
               同时也查repoId在数据库中Repo的targetPath 将其 写入了数据库中的version部分" . */
    private final Path targetPath;

    /* 本版本的文件夹结构 . 还原时据此重建目录结构与各目录的原文件属性 . */
    private FolderStructure folderStructure;

    /* 本版本内每个文件的内存投影 . 还原时据此重建每个文件 . */
    private List<File> files = List.of();

    /* 本实例装了多少东西 .
       **加载多少由取得的接口名显式声明** ( 见 Mapper 上那几个 getVersion* ) ;
       本字段只是把那份声明记下来 , 使误用当场失败 ,
       而不是拿一个只装了身份的实例去还原 , 静悄悄地写出空文件 . */
    /* 默认是 IDENTITY : 这是"从库里载入了一个已存在的版本 , 只装了身份"的常态 .
       **GENERATED 不是默认值** —— 它只由 Mapper.generateVersion 的装配口显式给出 ,
       因为"刚生成、等待备份"是一次具体动作的结果 , 不是对象的初始状态 . */
    private LoadScope loadedScope = LoadScope.IDENTITY;

    /* chunk 内容的读写端口 . 由 initBackUp 装入 , 备份结束即不再需要 ;
       载入历史版本时它为 null ( 那些版本不需要再写 chunk ) .
       原话 : "version对象应该有 List<chunkHash> 和 Map<chunkHash,Set<intnlFileId>> identityVerification
                以及 chunkManager 的字段 ." */
    private com.lsla.lslanoe.domain.repository.chunk.ChunkManager chunkManager;

    /* 本版本备份产生的 chunk 引用清单 ( chunkHash ) ——
       即表1 ( chunkHash-versionId ) 里属于本版本的那些行 .
       由 Mapper.generateVersion 装成空表 , 备份途中逐块累积 ,
       落库时由 Mapper.finishGenerateVersion 读走 .
       原话 : "在 List<chunkHash>中储存备份产生 chunkHash-versionId历史chunk引用" . */
    /* 本版本备份产生的 chunk 引用 ( 表1 的行 ) .
       **它是并发集合** : 各文件由多线程并发备份 , 每切出一块就把它登记进来 ——
       "切出" 与 "登记" 发生在同一个回调里 , 于是多线程同时写它是常态 .
       用 Set 而不是 List , 是因为这条数据天生是一条集合 :
       同一个哈希被多个文件切出、或被同一文件切出多次 , 表1 里都只该有一行 ;
       去重由集合自己完成 , 不必等到最后再并一遍 .
       只在 initBackUp 开始时创建 ( 见那里的说明 ) , 之后由各线程并发填充 . */
    private java.util.Set<String> chunkHashes = java.util.concurrent.ConcurrentHashMap.newKeySet();

    /* 仓库级的**历史身份识别表** : chunkHash -> 历史上命中过它的内部文件身份集合 .
       它是跨版本认出"同一文件的演进"的唯一依据 .
       由 Mapper.generateVersion 装载 ( 见那里的说明 ) ;
       载入历史版本时为 null —— 那些版本不再备份 , 也就不需要投票 .
       原话 : "Map<chunkHash,Set<intnlFileId>> identityVerification" . */
    private java.util.Map<String, java.util.Set<Long>> identityVerification;

    /* 职责实现 :
        构造一个空壳版本对象 . 用于"已分配 id , 备份尚在进行"的场合 .
    */
    /* 接口释意 :
        输入所属 repoId , 本版本 versionId , 产生时间 , 以及本版本的备份目标根路径 .
    */
    /* 接口职责 :
        建立版本的身份信息与它的备份目标 .
        文件夹结构与文件在此尚不存在 , 它们在备份填充或从数据库加载时才有 .
        **这个空壳绝不会进入数据库** :
        它只在一次备份进行之中短暂存在 ,
        备份成功则被填满并随事务一同提交 , 失败则连同事务一并回滚 ;
        故库里不会留下"只有 id 没有内容"的幽灵版本 .
        原话 : "只要Version存在于数据库中 , 那么其一定是完整的 ,
                不可能出现幽灵Version , 到时候 会让 事务来实现这个 ,
                只要备份失败那么直接回滚 , 不需要留下幽灵Version" .
        **目标根路径在构造时即已确定** : 它随版本的诞生一同落入数据库 ,
        版本备份的是哪个路径 , 自其诞生起就是确定的事实 ,
        不该等到备份那一刻才去查 .
        依据 : "versionEngine.generateVersion(repoId) 不只是分配了versionId ,
                同时也查repoId在数据库中Repo的targetPath 将其 写入了数据库中的version部分" .
        **本构造器不接收 chunkManager** :
        那个端口只在备份与还原时需要 , 以参数形式临时传入即可 ,
        无须让它成为本版本的常驻字段 .
    */
    Version(Long repoId, Long versionId, Instant generateTime, Path targetPath) {
        this.repoId = Objects.requireNonNull(repoId, "repoId");
        this.versionId = Objects.requireNonNull(versionId, "versionId");
        this.generateTime = Objects.requireNonNull(generateTime, "generateTime");
        this.targetPath = Objects.requireNonNull(targetPath, "targetPath");
    }

    /* 职责实现 :
        构造一个已持有元信息的版本对象 . 用于从数据库加载的场合 .
    */
    /* 接口释意 :
        输入所属 repoId , 本版本 versionId , 产生时间 , 备份目标根路径 ,
        文件夹结构 , 文件列表 .
    */
    /* 接口职责 :
        使本版本一经构造即持有还原所需的全部元信息 ,
        它自此即可参与还原 . 元信息的组装收在本类内部 ,
        使调用方只需提供数据而无须触碰本类的内部状态 .
        **chunkManager 不在其中** : 还原所需的那个组件 ,
        在还原时由调用方以参数传入 .
    */
    /* 职责实现 :
        构造一个**刚生成、等待备份**的版本 : 身份 + chunk 侧的两样装载 .
    */
    /* 接口释意 :
        输入身份 , 以及历史身份识别表 ( 可为空表 : 该仓库还没有任何历史 ) .
    */
    /* 接口职责 :
        只安放数据 ; 不扫描 , 不写库 , 也不决定装多少 ——
        那是 Mapper.generateVersion 的声明 .
        chunk 引用清单在这里是**空表** : 备份还没开始 , 它自然还没有块 .
    */
    /* 一致性 :
        竞写 : 无 .
        原子性 : 不涉及 .
    */
    Version(Long repoId, Long versionId, Instant generateTime, Path targetPath,
            java.util.Map<String, java.util.Set<Long>> identityVerification) {
        this(repoId, versionId, generateTime, targetPath);
        this.identityVerification = identityVerification == null
                ? new java.util.HashMap<>()
                : new java.util.HashMap<>(identityVerification);
        /* 只有走这个构造器 ( 由 generateVersion 装配 ) 才是"刚生成、等待备份" . */
        this.loadedScope = LoadScope.GENERATED;
    }

    Version(Long repoId, Long versionId, Instant generateTime,
            Path targetPath, FolderStructure folderStructure, List<File> files,
            LoadScope loadedScope) {
        this(repoId, versionId, generateTime, targetPath);
        this.folderStructure = folderStructure;
        this.files = List.copyOf(files);
        this.loadedScope = Objects.requireNonNull(loadedScope, "loadedScope");
    }

    /* 职责实现 :
        取得本实例装到了哪一档 .
    */
    /* 接口释意 :
        无输入 , 输出加载档位 .
    */
    /* 接口职责 :
        供调用方核对 : 手上这份实例是否装够了它要做的那件事 .
        **它不是一个业务状态** , 而是"这份内存副本的完备程度" ;
        故它不参与任何一致性判断 , 也不随业务动作变化 ,
        除了 initBackUp 把一份空壳填成 CONTENT .
    */
    public LoadScope getLoadedScope() {
        return loadedScope;
    }

    /* 职责实现 :
        校验本实例装够了 act 所需的那一档 .
    */
    /* 接口释意 :
        输入所需档位 , 以及调用方动作的名字 ( 仅用于错误信息 ) .
    */
    /* 接口职责 :
        **装得不够就当场失败** : 否则拿一个只装了身份的实例去还原 ,
        会静悄悄写出空文件 —— 那比抛错糟糕得多 .
        错误信息里点明应该改用哪一个载入接口 , 使误用一眼可见 .
    */
    private void requireScope(LoadScope needed, String act) {
        if (loadedScope.compareTo(needed) < 0) {
            throw new IllegalStateException(act + " 需要 " + needed + " 档的实例 , 但 version "
                    + versionId + " 只装到 " + loadedScope
                    + " ; 请改用 Mapper 上对应的 getVersion* 接口载入 .");
        }
    }

    /* 职责实现 :
        取得本版本的备份目标根路径 .
    */
    /* 接口释意 :
        无输入 , 输出目标根路径 .
    */
    /* 接口职责 :
        供备份时扫描目标树 . 它随版本的诞生一同确定 ,
        是"这个版本备份的是哪棵树"的唯一依据 .
    */
    public Path getTargetPath() {
        return targetPath;
    }

    /* 职责实现 :
        暴露本版本所属的 Repo 的 id .
    */
    /* 接口释意 :
        无输入 , 输出所属 repoId .
    */
    /* 接口职责 :
        供持久化层在落库时标明这份元信息属于哪个 repo .
    */
    public Long getRepoId() {
        return repoId;
    }

    /* 职责实现 :
        暴露本版本的 id .
    */
    /* 接口释意 :
        无输入 , 输出本版本的 versionId .
    */
    /* 接口职责 :
        供持久化层在落库时标明这份元信息属于哪个版本 ;
        也是 chunk 引用登记时 , 表1 ( chunkHash-versionId ) 的那一半 .
    */
    public Long getVersionId() {
        return versionId;
    }

    /* 职责实现 :
        暴露本版本的产生时刻 .
    */
    /* 接口释意 :
        无输入 , 输出产生时刻 .
    */
    /* 接口职责 :
        供持久化层落库 ;
        面向使用者的呈现 , 归查询侧的 QueryMapper / QueryService .
        原话 : "目前还不需要查看Version的具体信息的纯读操作 ,
                后面如果用户需要的话 就让 查询引擎去实现即可" .
    */
    public Instant getGenerateTime() {
        return generateTime;
    }

    /* 职责实现 :
        暴露本版本的文件夹结构 .
    */
    /* 接口释意 :
        无输入 , 输出本版本的文件夹结构 .
    */
    /* 接口职责 :
        **它只服务于持久化层** : 落库时要把文件夹结构写进数据库 , 得先拿到它 .
        **返回 null 是一个有意义的答案 , 不是缺失** :
        它表示本版本备份的是一个**单个文件** , 而非一棵目录树 .
        那时版本的全部数据就是 files 里那一个文件 , 其相对路径为空 .
        还原与落库都靠这条判断分别处置两种形态 .
        **面向使用者的只读查询 , 目前不需要** :
        版本的具体信息该由谁呈现 , 是查询侧的职责 ,
        由 QueryMapper + QueryService 承担 , 不由本类开一个对外的查询口 .
        原话 : "目前还不需要查看Version的具体信息的纯读操作 ,
                后面如果用户需要的话 就让 查询引擎去实现即可" .
    */
    public FolderStructure getFolderStructure() {
        requireScope(LoadScope.META_INFO, "getFolderStructure");
        return folderStructure;
    }

    /* 职责实现 :
        暴露本版本内的全部文件 .
    */
    /* 接口释意 :
        无输入 , 输出本版本内各文件的只读视图 .
    */
    /* 接口职责 :
        **它只服务于持久化层** : 落库时要把全部文件的基本信息 ,
        历史身份与 chunk 顺序表写进数据库 , 得先拿到它们 .
        **面向使用者的只读查询 , 目前不需要** :
        版本的具体信息该由谁呈现 , 是查询侧的职责 ,
        由 QueryMapper + QueryService 承担 , 不由本类开一个对外的查询口 .
        原话 : "目前还不需要查看Version的具体信息的纯读操作 ,
                后面如果用户需要的话 就让 查询引擎去实现即可" .
    */
    public List<File> getFiles() {
        requireScope(LoadScope.META_INFO, "getFiles");
        return Collections.unmodifiableList(files);
    }

    /* 职责实现 :
        扫描备份目标树 , 产出本版本的文件夹结构与全部尚未完成切分的 File .
    */
    /* 接口释意 :
        输入备份目标根路径 , 本版本的 versionId , 以及本版本所属的 repoId ;
        输出本次扫描的结果 .
    */
    /* 接口职责 :
        **本方法不向外暴露** : 它是备份这一步内部的工具 ,
        外部只需调用 backUp 这一个动作 , 便完成从扫描到入库的全过程 .
        原话 : "version的fill 和 scan 接口都不需要对外界暴露 ,
                其本质上就是工具静态函数 ,
                甚至需要fill 这个函数 , 我认为 直接 version.backUp() 即可" .
        扫描的实质由静态工具 TargetTreeScanner 承担 ; 本方法只是它的转交 ,
        使"扫描的产物装在本版本里"这一关系仍由本类表达 .
        **它只读目标树 , 不写任何东西** :
        它不切分文件 , 不写 chunk 行 , 不改写缓存 , 不触碰数据库 .
        至于文件的内容如何切分入库 , 那是各 File 自身的职责 .
        失败场景 : 目标路径不可达 , 或遍历过程中遇到不可读的条目 , 抛出 IOException .
    */
    private static TargetTreeScanner.ScanResult scanTargetTree(Path targetRootPath,
            Long versionId, Long repoId) throws java.io.IOException {
        return TargetTreeScanner.scan(targetRootPath, versionId, repoId);
    }

    /* 职责实现 :
        填充本版本的文件夹结构与文件 .
    */
    /* 接口释意 :
        输入文件夹结构与文件列表 .
    */
    /* 接口职责 :
        在扫描与切分完成后调用 , 使本版本具备还原能力 .
        **本方法不向外暴露** : 它是备份这一步内部的工具 ,
        外部只需调用 backUp 这一个动作 , 便完成从扫描到入库的全过程 .
        原话 : "version的fill 和 scan 接口都不需要对外界暴露 ,
                其本质上就是工具静态函数 ,
                甚至需要fill 这个函数 , 我认为 直接 version.backUp() 即可" .
        **它不需要任何状态检查** :
        备份的对象永远是一个刚刚建出来的新版本 ,
        不存在"对某个已完成的历史版本再填一次"这种路径 ,
        故无须一个"是否允许写入"的状态位去挡它 .
        原话 : "Version也不需要 isWritable这个状态了" .
    */
    private void fill(FolderStructure folderStructure, List<File> files) {
        this.folderStructure = folderStructure;
        this.files = List.copyOf(files);
    }

    /* 职责实现 :
        实现 Version 承诺的 initBackUp : 扫描目标 , 逐文件切分与入库 , 把本次备份的产出暂存在内存 .
    */
    /* 接口释意 :
        输入 chunkManager —— 只此一个参数 .
        **不再收身份快照** : 本阶段不做内存去重 ,
        chunk 的字节由各 File 直接新增进库 , 去重交给数据库 ;
        跨版本的文件身份识别 ( 原按快照投票 ) 本阶段也不做 ,
        每个文件先以自身 fileId 作为内部身份 .
    */
    /* 接口职责 :
        **本接口由 Mapper.generateVersion 造出的空壳调用** :
        那时它只有身份 ( IDENTITY 档 ) , 本接口把它填成 CONTENT 档 .
        它完成"一个版本从无到有"的全过程 , 分三件 , 且只做这三件 :
            一 , **扫描** : 经 TargetTreeScanner 遍历 targetPath ,
                产出本版本的 FolderStructure 与全部 File
                ( 目录型 : 结构非 null ; 单文件型 : 结构为 null , 文件恰好一个 ) ;
            二 , **并发逐文件备份** ( 这一步是多线程的 ) :
                本方法**先新建一份并发集合** ( chunkHashes ) 作为本次备份的引用台账 ,
                再把每个 File 派到一个线程上 , 调
                `initBackUp(source , chunkManager , identityVerification , chunkHashes)` :
                源路径一律是 备份目标根.resolve(该文件的相对路径) ;
                第三个参数是第一步生成时**装载进来的历史身份识别表** ( 只读共享 ) ;
                **第四个参数就是那份并发集合** —— 各线程每切出一块就登记进去 ;
                各 File 在此过程中**直接把 chunk 字节新增进库**
                ( 不去重 , 由数据库的"先到者定内容"裁决 ) ,
                并把自己的 chunkHashList 与内部身份填进自身 .
                线程数取 min( 文件数 , 可用处理器数 ) ; 任一文件失败即整体失败 .
                原话 : "version应该拥有一个 Set<chunkHash> 专门为了 initBackUp()接口的实现准备的变量 ,
                        其应该是多线程插入安全的 ( set会实现自动去重)" .
            三 , **内存暂存本次备份的引用** :
                两样 , 来源不同 ——
                    chunkHash-versionId   = 那份并发集合 ( 已去重 , 与文件无关 )
                    chunkHash-intnlFileId = 各文件的 intnlFileId ( 逐文件的判断 )
                前者在本类身上 , 后者留在 File 里 ;
                真正的落库由 Mapper.finishGenerateVersion 读这两处写入 .
        **本接口不写元信息** : 它只造出内存里那份全貌 ;
        版本的元信息 , 以及上面那两张引用表的落库 , 归 Mapper.finishGenerateVersion .
        **本接口写 chunk 字节** , 但那是经 chunkManager 交出去的 ——
        本类不碰数据库 , 也不碰 chunk 的存放形态 .
        **两种目标形态在这里不分叉** :
        targetPath.resolve("") 就是 targetPath 自己 ,
        故目录型与单文件型共用同一条取源路径的算法 .
        **失败即整体作废** : 本接口在事务之内被调用 ,
        抛错由调用方的事务回滚 , 库里不会留下半个版本 ;
        目标路径不可达时由扫描抛出 IOException / BackupPathUnreachableException .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
               chunk 字节由各 File 直接新增 , 同一块可能被多个文件同时写 ;
               这不成问题 —— 同一 chunkHash 对应的内容必然相同 ,
               数据库侧"先到者定内容"即可 .
        原子性 : 本接口自身不保证原子 ; 它运行在调用方划定的事务之内 ,
                 由事务给出"全成或全不成" .
    */
    public void initBackUp(ChunkManager chunkManager) throws java.io.IOException {
        Objects.requireNonNull(chunkManager, "chunkManager");
        requireGenerated("备份");
        java.nio.file.Path targetRoot = requireInitializedTarget();

        /* 一 , 记下 chunk 端口 : 本方法内部把它转递给每个文件 . */
        this.chunkManager = chunkManager;

        /* 二 , 扫描 : 产出本版本的全貌 ( 目录树与全部文件 ) .
           扫描是单线程的 : 它只是一次目录遍历 , 并行读同一棵树没有收益 . */
        TargetTreeScanner.ScanResult scanned = scanTargetTree(targetRoot, versionId, repoId);
        fill(scanned.folderStructure(), scanned.files());

        /* 三 , **为本次备份新建一份并发集合** , 作为"本版本用到了哪些 chunk"的台账 .
           每切出一块就登记进来 , 各线程同时写它 ——
           故它必须是并发实现 ( ConcurrentHashMap.newKeySet ) ,
           靠它自己完成去重 , 不必等全部跑完再并一遍 .
           集合在**每次备份开始时**新建 : 上一次的台账属于上一次 ,
           沿用会把旧引用混进新版本 . */
        this.chunkHashes = java.util.concurrent.ConcurrentHashMap.newKeySet();

        /* 四 , **多线程逐文件备份** : 每个文件各自切分 、 写块 、 投票 、 登记 .
           线程数取 min( 文件数 , 可用处理器数 ) :
           文件数少于处理器时多开线程没有意义 ;
           而切分是 CPU 与 IO 混合的重活 , 按处理器数铺开即可 .
           本阶段不设上限以外的调度策略 ( 不排队 、 不限流 ) . */
        if (!files.isEmpty()) {
            int parallelism = Math.min(files.size(),
                    Math.max(1, Runtime.getRuntime().availableProcessors()));
            java.util.concurrent.ExecutorService pool =
                    java.util.concurrent.Executors.newFixedThreadPool(parallelism);
            try {
                List<java.util.concurrent.Callable<Void>> tasks = new java.util.ArrayList<>(files.size());
                for (File file : files) {
                    java.nio.file.Path source = targetRoot.resolve(file.getRelativePath());
                    tasks.add(() -> {
                        file.initBackUp(source, chunkManager, identityVerification, chunkHashes);
                        return null;
                    });
                }
                /* invokeAll 等全部结束 ; 任一失败都会以 ExecutionException 返回 ,
                   不会静默地把"没备份完"当成成功 . */
                for (java.util.concurrent.Future<Void> f : pool.invokeAll(tasks)) {
                    try {
                        f.get();
                    } catch (java.util.concurrent.ExecutionException e) {
                        Throwable cause = e.getCause();
                        if (cause instanceof java.io.IOException io) {
                            throw io;
                        }
                        if (cause instanceof RuntimeException runtime) {
                            throw runtime;
                        }
                        throw new java.io.IOException("文件备份失败", cause);
                    }
                }
            } catch (InterruptedException e) {
                /* 被中断 : 恢复中断标志 , 让上层看见"这次备份没做完" . */
                Thread.currentThread().interrupt();
                throw new java.io.IOException("备份被中断", e);
            } finally {
                pool.shutdownNow();
            }
        }

        /* 五 , 本实例自此装满了内容 : chunk 顺序表与内部身份都已在各 File 身上 ,
           而 chunk 引用台账就是刚填满的那个并发集合 . */
        this.loadedScope = LoadScope.CONTENT;
    }

    /* 职责实现 :
        交出本版本的 chunk 引用清单 ( 表1 里属于本版本的 chunkHash ) .
    */
    /* 接口释意 :
        无输入 ; 输出只读视图 .
    */
    /* 接口职责 :
        供 Mapper.finishGenerateVersion 写入表1 ;
        未备份过的实例 ( 不是 GENERATED 之后的档 ) 交出空表 .
        **它不含内部身份** : 身份在各 File 身上 , 由
        getFiles().get(i).getIntnlFileId() 取得 —— 那是表2 的来源 .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
        原子性 : 单次读取 ; 表在 initBackUp 结束后不再变动 .
    */
    public java.util.Set<String> getChunkHashes() {
        return java.util.Collections.unmodifiableSet(chunkHashes);
    }

    /* 职责实现 :
        交出本次装载进来的历史身份识别表 .
    */
    /* 接口释意 :
        无输入 ; 输出只读视图 ( chunkHash -> 历史上命中过它的 intnlFileId 集合 ) .
    */
    /* 接口职责 :
        供 File.initBackUp 投票 ; 载入历史版本时为空表 .
        **它是读的那一半** : 投票只读它 , 绝不改写它 ——
        写入"这次认出了什么"是 finishGenerateVersion 的事 .
    */
    /* 一致性 :
        竞写 : 本阶段不处理 .
        原子性 : 只读视图 ; 内部表在装载后不再变动 .
    */
    public java.util.Map<String, java.util.Set<Long>> getIdentityVerification() {
        return identityVerification == null
                ? java.util.Map.of()
                : java.util.Collections.unmodifiableMap(identityVerification);
    }

    /* 职责实现 :
        校验本实例确实是"刚生成 , 等待备份"的那一档 .
    */
    /* 接口职责 :
        **不许把一个已存在的历史版本再备份一次** :
        它已经有结构有文件 , 再跑一遍会把它们覆盖掉 ,
        并在表1 里留下两批不同时刻的引用 .
        故这一条不是防手滑 , 是防数据错乱 .
    */
    private void requireGenerated(String act) {
        if (loadedScope != LoadScope.GENERATED) {
            throw new IllegalStateException(act + " 只接受刚生成的版本 ( GENERATED 档 ) , 但 version "
                    + versionId + " 处于 " + loadedScope + " ; 载入来的历史版本不该被再备份一次 .");
        }
    }

    /* 职责实现 :
        取得备份目标根 , 未初始化即报错 .
    */
    /* 接口释意 :
        无输入 , 输出本版本的备份目标根路径 .
    */
    /* 接口职责 :
        targetPath 由 Mapper.generateVersion 在造出本实例时写入 ,
        故它一定存在 ; 这里只是把"不存在"这一种坏状态明确报出来 ,
        免得拿一个 null 去 resolve 而抛 NPE .
    */
    private java.nio.file.Path requireInitializedTarget() {
        if (targetPath == null) {
            throw new IllegalStateException("version 缺少备份目标根: version " + versionId);
        }
        return targetPath;
    }

    /* 职责实现 :
        实现Version承诺的 将Version整体还原到指定路径下 .(需要Repo调用和协助)
    */
    /* 接口释意 :
        输入还原输出根目录 , 以及 chunkManager .
        **这个输出根由调用方算定** : 目录型 Repo 传 <指定位置>/<原目录名> ,
        文件型 Repo 传 <指定位置>/<原文件名> .
        **本版本不知道 RepoType , 也不需知道** —— 形态信息全在自身元信息里
        ( folderStructure 是否为 null ) .
        注 : 上面那个"<指定位置>/<原文件名>"的算法写在 Repo.resolveOutputRoot 里 ,
        但**当前没有用例调用它** : 编排方直接把调用方给的路径传进来 ,
        故实际传入的就是调用方指定的那个位置 .
    */
    /* 接口职责 :
        **两种形态共用同一个入口 , 由文件夹结构是否为 null 区分** :
        一 , **目录型 ( folderStructure != null )** :
            第一步输出本版本的文件夹结构 ( 根节点相对路径为空 , 即输出根本身 ) ;
            第二步逐个输出本版本内的文件 , 文件依其相对路径在已输出的结构中定位 ;
            第三步在全部文件写入完毕之后 , 恢复各文件夹的属性 .
        二 , **单文件型 ( folderStructure == null )** :
            本版本的全部数据就是那一个文件 , 而它就是还原根本身 ,
            故直接写到输出根上 , 不建任何目录层 .
            这正是备份时 TargetTreeScanner 对这一形态的产出的逆运算 :
            那时文件列表恰好一个 , 其相对路径为空 .
        **chunkManager 由调用方传入** , 交给各 File ,
        由它们自行依 chunk 哈希顺序表读出内容并写出 .
        本版本自身不持有该端口 , 故须由调用方把它传进来 .
        **它不需要检查"这个版本是否已初始化"** :
        凡是能被还原的版本 , 都来自数据库 ;
        而**只要一个 Version 存在于数据库中 , 它就一定是完整的** ,
        不存在半截的版本 , 也不存在幽灵版本 .
        原话 : "只要Version存在于数据库中 , 那么其一定是完整的 ,
                不可能出现幽灵Version , 到时候 会让 事务来实现这个 ,
                只要备份失败那么直接回滚 , 不需要留下幽灵Version" .
    */
    public void restoreTo(Path targetPath, ChunkManager chunkManager)
            throws java.io.IOException {
        Objects.requireNonNull(targetPath, "targetPath");
        Objects.requireNonNull(chunkManager, "chunkManager");
        requireScope(LoadScope.CONTENT, "restoreTo");
        if (folderStructure == null) {
            /* 单文件 repo : 本版本的全部数据就是这一个文件 , 而它就是还原根本身 ,
               故写到输出根上即可 , 不建目录层 .
               契约上文件列表恰好一个 ; 不满足即元信息本身就不成立 , 直接报错 ,
               不当成"随便写哪一个" 或 "写全部" . */
            if (files.size() != 1) {
                throw new IllegalStateException(
                        "单文件版本应恰好有一个文件 , 实际 " + files.size() + " 个: version " + versionId);
            }
            files.get(0).outPutFileToPath(targetPath, chunkManager);
            return;
        }
        java.nio.file.Files.createDirectories(targetPath);
        folderStructure.outPutFolderStructureTo(targetPath);
        for (File file : files) {
            file.outPutFileToFolder(targetPath, chunkManager);
        }
        folderStructure.outPutFolderMetaData(targetPath);
    }
}
