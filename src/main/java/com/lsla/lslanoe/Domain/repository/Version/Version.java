package com.lsla.lslanoe.Domain.repository.Version;

import com.lsla.lslanoe.Domain.repository.Version.VersionMetaInfo.File;
import com.lsla.lslanoe.Domain.repository.Version.VersionMetaInfo.FolderStructure;
import com.lsla.lslanoe.Domain.repository.Version.VersionMetaInfo.TargetTreeScanner;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkCacheSnapshot;
import com.lsla.lslanoe.Domain.repository.common.chunk.ChunkRefWriter;
import com.lsla.lslanoe.Domain.repository.common.chunk.FileRef;

import java.nio.file.Path;
import java.time.Instant;
import java.util.Collections;
import java.util.List;
import java.util.Objects;

/* 组件释意 :
    Version 是 **repo 的逻辑语义空间内的两大主业务对象之一** ,
    与 Repo 同属一个语义空间 , 同处一个包 .
    原话 : "首先得设计 repo这个包 , 这个包就是整个 逻辑语义空间 ,
            里面组件主要包括repo和version , 这两个是很重要的业务对象" ;
           "Version和Repo应该是位于同一个包内" .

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
    同一 repo 下的不同版本共用同一个 chunk 仓库 , 去重决定了同一份内容
    在多个版本间只有一份 chunk ;
    故本版本对 chunk 的关系 , 表达为"引用"而非"拥有" .
    删掉本版本 , 释放的是它那一份引用 , 而 chunk 本身还在 ;
    它是否真的无人再要 , 那要问全表 , 不是本版本自己能回答的 .

    **它的大部分业务操作都是有 一致性需要的** :
    它的初始备份 , 删除 , 以及还原操作 , 都需要悲观锁来保证一致性 ,
    因为这些操作都会触及本 repo 的 chunk 仓库 , 而 chunk 仓库被多个版本共享 .
    原话 : "并且其大部分业务操作 都是 有 着 一致性需要的 ,
            所以将其 拆分出来 , 但是由于当前的备份机制 , 导致其 初始备份 , 删除 ,
            以及还原操作 都需要悲观锁 来保证一致性" .

    **它的生命周期 , 现由持久化层 ( Mapper ) 负责** :
    创建 , 加载 , 卸载 , 三件事都是"数据进 , 数据出" ,
    没有一件需要另立一个组件 ;
    而另立组件的代价 , 是本类的引用要在好几个地方之间转手 ,
    反而把"谁持有 Version"这件事弄复杂 .
    本类不自行决定自己何时被造出 , 何时被销毁 .
    原话 : "versionEngine这个组件没有存在的必要 ,
            我认为在最新的设计和我们的一致性讨论下 ,
            version 实例 的生命周期 由 mapper进行负责即可" .

    **它同时是"目标树扫描"这件事的归属者** :
    扫描由静态工具 TargetTreeScanner 承担 , 它产出本版本的文件夹结构
    与全部尚未完成切分的 File .
    之所以收在 VersionMetaInfo 包而非另立组件 , 是因为扫描的产物正是
    "一个版本的全貌" , 而那正是 VersionMetaInfo 这个包的全部内容 ;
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

    六 , **还原所需的那条 chunk 仓库路径** . ( 它**不是**影射数据 , 只是还原的输入 )
        还原时 , 本类要据此把 chunk 读出来 , 拼回原文件 ;
        **但本类并不持有它** ——
        这条路径本就不属于版本的影射数据 ,
        它是"整个 repo 共用的一条仓库路径" ,
        版本只是**在还原那一刻以参数接收它** .
        原先这条路径归 chunk 管理器独占 , 由外部以组件引用的形式传入 ;
        那个组件现已解散 , 故改为**以路径参数的形式传入** ,
        由静态工具 ChunkFiles 负责实际的读写 .
        路径作为参数传递 , 反而使"谁在用哪条仓库"一目了然 ,
        不必再靠"谁持有它"来划定作用域 .
        原话 : "不需要chunkManager这些东西本质上 , Version和Repo内部只需要持有影射的数据即可 ,
                不需要用什么 engine和 manager帮助其管理其数据 ,
                如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" .

    **chunk 文件本身不归本版本独占** :
    同一个 repo 下的不同 version 共用同一个 chunk 仓库 ,
    去重决定了同一份内容在多个版本间只有一份 chunk .
    故 chunk 的**内容**归整个 repo 所有 ,
    本版本只是通过自己的 chunk 引用标记 , 声明"我需要它们" ;
    删掉本版本时 , 也只是释放本版本对它们的那一份引用 ,
    而非删除它们 .
    原话 : "因为同一个Repo下的不同Version共用同一个chunk仓库 ,
            所有Version的还原得借助Repo" .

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
    三 , **一个待删除标记** ( isRemoved ) : 那是"伪删除"的凭据 ,
        详见 removeSelf .
*/
/* 职责和边界 :
    配合Repo所有的chunk文件 , 利用Version 自身的数据 , 将 repo的历史形态 还原到 指定路径下 .

    边界 :
    1. 只使用内存中已加载的元信息完成还原 , 还原过程中不回查数据库 .
    2. 只读自己的 chunk 仓库 , 只写输出目录 , 不触碰备份目标路径 .
    3. **备份与还原由其所有者 Repo 调用** .
       原话 : "repo承诺的还原和备份version的 接口实现 应该是 调用 versionEngine加载version ,
              versionEngine的 loadVersion(Long versionId) 会返回 Version实例 ,
              然后 repo调用Version提供的 备份.initBackUp() 和 还原 restoreTo() 实现的" .
       故本类的 backUp 与 restoreTo 是 public , 由 Repo 直接调用 ;
       但外部不得绕过 Repo 直接使用本类做任何事 .
       原话 : "甚至需要fill 这个函数 , 我认为 直接 version.backUp() 即可" .
    4. 构造器对外可见 , 是因为持久化层需要据此产出
       "已分配 id 的空壳"或"已持有元信息"的实例 ;
       但外部不得绕过 Repo 直接使用本类做任何事 .
    5. 输出的实质动作由子组件完成 : 目录结构由 FolderStructure 输出 , 文件由 File 输出 ,
       本类只负责编排它们的先后次序 .
    6. **本类只读内存缓存 , 绝对不改写它** .
       原话 : "我认为Version 和 file 这两个组件 的 职责 应该 改一下 ,
              就是他们都只能读缓存 , 绝对不应该让他们改写缓存" .
       故本类的 backUp 只**读取**那份身份快照 , 不改写它 ;
       快照的刷新由 Repo 在备份提交之后统一完成 .
    7. **本类不持有 chunk 部件** . 备份期间所需的外部资源 ,
       一律由外部以参数传入 , 本类只是向下转交 , 自身不留存 ;
       切分与投票是 File 自身的机制 , 不经本类转交 .
       原话 : "version的 initBackUp接口, 直接需要 chunkFileSys作为 参数 ,
                直接把 chunkFileSys这个子组件的引用传进去 , 让version可以对其进行调用" ;
               "在 file.initBackUp() 的实现中 提供多线程新增写入安全的 chunk新增去重机制" .
       **传入的是三样** : chunk 仓库路径 , 身份识别缓存快照 , 引用登记的出口 ;
       去重集合由本类在本次备份之内建立 , 用完即弃 , 不跨备份存活 .
       **本类也不持有 chunk 相关的状态** :
       仓库本身归整个 repo 所有 .
       **还原所需的那条 chunk 仓库路径 , 以参数形式传入 , 自身不留存** .
       原话 : "并且维护一个只在version整体备份操作生命期间为了 去重chunk 而存在的局部临时缓存" .
    8. **本类不自行创建 Version** . 它的创建必须经由持久化层 ,
       因为 Version 的生命周期由持久化层统一管理 .
    9. **本类不自行删除自己** . 它的销毁随持久化层的卸载与删除一并发生 .
    10. **扫描由静态工具 TargetTreeScanner 承担** ,
        产出本版本的文件夹结构与全部尚未完成切分的 File ,
        再由本类的 fill 把它们收进本版本 .
        扫描只读目标树 , 不写任何东西 ; 它不切分文件 , 不写 chunk 仓库 , 不改写缓存 ,
        不触碰数据库 . 这些是各 File 自身的职责 .
        **扫描与填充都不对外界暴露** :
        它们是备份这一步内部的工具 ,
        外部只需调用 backUp 这一个动作 , 便完成从扫描到入库的全过程 .
        原话 : "version的fill 和 scan 接口都不需要对外界暴露 ,
                其本质上就是工具静态函数" .
    11. **本类不写数据库** :
        本包 ( version ) 根本不导入任何**项目内的**持久化组件类型 ,
        数据库的访问路径对本包不存在 , 而非"存在但不使用" .
        备份产生的数据由持久化层在保存时持久化 ,
        备份过程中的 chunk 引用经**引用登记的出口** ( ChunkRefWriter ) 交出去 ,
        本类自己不触碰数据库 .
        原话 : ".initBackUp()不做数据库的写入 , 将Version备份产生的数据
                (folderStruction , 所有files的基本信息 , 历史身份 , chunkHashOrderList)
                的持久化到数据库 由 unLoadVersion 实现" .
        **注意措辞的一处放宽** : 那个出口的接口声明里带 `throws SQLException` ,
        而 java.sql 是 JDK 的类型 , 不是项目内的持久化组件 ;
        故本条纪律从"不导入任何持久化相关的类型"
        收窄为"不导入任何项目内的持久化组件类型" .
    12. **本类也不持有"是否已初始化"或"是否允许写入"的状态** :
        那两个状态位 , 连同 VersionState 那个枚举 , 一并取消了 .
        "库里是否存在一个半截的版本"这个问题 ,
        改由**事务**回答 , 而不是由本类自己记一个位 .
        原话 : "Version也不需要 isWritable这个状态了" .
    13. **本类不提供面向使用者的纯读查询** :
        版本的具体信息该由谁呈现 , 是查询侧的职责 ,
        将来由 QueryEngine 承担 ;
        本类那些 getter 只是**为持久化层**而设 ,
        不是给外部看的窗口 .
        原话 : "目前还不需要查看Version的具体信息的纯读操作 ,
                后面如果用户需要的话 就让 QueryEngine去实现即可" .
*/

public class Version {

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

    /* 本版本是否已被标记为待删除 . 这是"伪删除"的凭据 :
       它先落在这个字段上 , 再由 repository 的写回动作扫描并真正清除本版本的元信息 .
       原话 : "version.removeSelf(); 的实现机制应该同理" . */
    private boolean isRemoved;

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
        **本构造器不接收 chunk 仓库路径** :
        那条路径只在还原时需要 , 以参数形式临时传入即可 ,
        无须让它成为本版本的常驻字段 .
    */
    public Version(Long repoId, Long versionId, Instant generateTime, Path targetPath) {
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
        **chunk 仓库路径不在其中** : 还原所需的是那条 chunk 仓库路径 ,
        它在还原时由调用方以参数传入 .
    */
    public Version(Long repoId, Long versionId, Instant generateTime,
            Path targetPath, FolderStructure folderStructure, List<File> files) {
        this(repoId, versionId, generateTime, targetPath);
        this.folderStructure = folderStructure;
        this.files = List.copyOf(files);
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
        面向使用者的呈现 , 归查询侧的 QueryEngine .
        原话 : "目前还不需要查看Version的具体信息的纯读操作 ,
                后面如果用户需要的话 就让 QueryEngine去实现即可" .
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
        **面向使用者的只读查询 , 目前不需要** :
        版本的具体信息该由谁呈现 , 是查询侧的职责 ,
        将来由 QueryEngine 承担 , 不由本类开一个对外的查询口 .
        原话 : "目前还不需要查看Version的具体信息的纯读操作 ,
                后面如果用户需要的话 就让 QueryEngine去实现即可" .
    */
    public FolderStructure getFolderStructure() {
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
        将来由 QueryEngine 承担 , 不由本类开一个对外的查询口 .
        原话 : "目前还不需要查看Version的具体信息的纯读操作 ,
                后面如果用户需要的话 就让 QueryEngine去实现即可" .
    */
    public List<File> getFiles() {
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
        它不切分文件 , 不写 chunk 仓库 , 不改写缓存 , 不触碰数据库 .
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
        完成本版本的备份 , 并产出本次备份的汇总结果 .
    */
    /* 接口释意 :
        输入本次备份所需的 chunk 仓库路径 , 身份识别缓存快照 , 与引用登记的出口 ;
        输出本次备份的汇总结果 .
    */
    /* 接口职责 :
        本接口完成"一个版本从无到有"的全过程 , 它是备份的关键动作 .
        它把此前分散在 Version 之上的编排收纳进来 , 使"备份"这一动作
        在调用者看来是**一个 Version 完成它自己的备份** , 而非调用者代它编排若干步骤 ;
        扫描与填充都收在这一个动作之内 , 外部无须知道中间有哪几步 .

        **本接口不写数据库** :
        它扫描目标树 , 令各 File 完成切分与投票 ,
        把新 chunk 写入 chunk 仓库 , 并产出待刷新的缓存数据 .
        本版本备份产生的一切数据 ( 文件夹结构 , 全部文件的基本信息 ,
        文件的历史身份 , chunk 哈希顺序表 ) 的**持久化 ,
        由 Mapper.save(version) 完成** .
        原话 : ".initBackUp()不做数据库的写入 , 将Version备份产生的数据
                (folderStruction , 所有files的基本信息 , 历史身份 , chunkHashOrderList)
                的持久化到数据库 由 unLoadVersion 实现" .
        之所以如此分工 : 本接口的产出是一批"尚未落库"的数据 ,
        若在此处就写库 , 那么一旦后续的落库动作失败 , 库里就留下一个
        与 chunk 仓库不一致的版本 ; 分开之后 , 保存时才统一落库 ,
        内存与数据库的边界因而清晰 .
        **两张引用表的登记也不由本接口直接做** :
        它经引用登记的出口 ( ChunkRefWriter) 交出去 ,
        由调用方用 Mapper 实现 .

        其内部包含三部分 :
        一 , **扫描** : 经由静态工具 TargetTreeScanner 遍历目标树 ,
            产出本版本的文件夹结构与全部 File ,
            再由本类的 fill 把它们收进本版本 .
            此时的 File 均未完成切分 : 它们已持有相对路径与文件身份 ,
            但没有 chunk 哈希顺序表 , 也没有内部身份 .
        二 , **向各 File 转交备份所需的资源** :
            本接口收到的 chunk 仓库路径 , 身份识别缓存快照 , 与引用登记的出口 ,
            原封不动地向下传给各 File 的 initBackUp() ;
            另由本类在本次备份之内建立一个去重集合 , 一并传下 .
            它们供各 File 写入新 chunk , 原子去重 , 与身份识别投票 ,
            并在各自完成前登记引用 .
            原话 : "version的 initBackUp接口, 直接需要 chunkFileSys作为 参数 ,
                    直接把 chunkFileSys这个子组件的引用传进去 , 让version可以对其进行调用" ;
                   "在 file.initBackUp() 的实现中 提供多线程新增写入安全的 chunk新增去重机制" .
            **身份快照必须是在备份开始前定格的** :
            它反映的是本次备份开始之前的身份分布 ,
            若在备份中途才定格 , 刚登记的身份会影响后续文件的投票 ,
            投票结果将随线程调度而变 .
            原话 : "在整个Version初始化备份过程中,缓存必须是基于上一次Version的 ,
                    直到本次备份结束后才统一由Version层更新缓存" .
        三 , **逐文件备份** : 多线程地调用各 File 的 initBackUp() , 使每个文件各自完成
                切分 , 投票 , chunk 仓库维护与身份识别 .
                文件之间可以并行 , 因为单个文件内部的切分必然是串行的 ;
                而并行之所以安全 , 是因为各 File 在此期间**只读**那份身份快照 , 不改写它 ,
                且各 File 就"谁写这块 chunk"的争夺被去重集合原子地裁决 ,
                不依赖线程调度 .
                投票所依据的始终是上一次备份留下的身份分布 , 结果不受线程调度影响 .
        **扫描与填充都不对外界暴露** :
        外部只需调用本接口这一个动作 , 便完成从扫描到入库的全过程 ,
        无须知道中间有哪几步 .
        原话 : "version的fill 和 scan 接口都不需要对外界暴露 ,
                其本质上就是工具静态函数 ,
                甚至需要fill 这个函数 , 我认为 直接 version.backUp() 即可" .
        **本接口不改写 chunk 缓存** :
        那是 Repo 的内存镜像 , 由 Repo.refreshChunkMirror() 在备份提交后重建 ;
        本接口只读取它的一份快照 .
        **本接口会写 chunk 仓库** : 备份过程中新出现的 chunk ,
        由各 File 直接写入本 Repo 的 chunk 文件仓库 ,
        写入方式是"临时文件 + 原子改名" , 故读者要么看不到 , 要么看到完整的一份 .
        这不是数据库写入 , 不违反上述分工 .
        **次序不可颠倒** : 先写 chunk 文件 , 后登记引用 ;
        反了会产生悬挂引用 .
        **引用登记由各 File 经引用登记的出口交出去** ;
        本接口不直接触碰数据库 , 那是持久化层的事 .
        汇总结果含三部分 :
        一 , 本版本全部文件各自用到的 chunk 哈希顺序表 , 与其内部身份 ;
        二 , 本版本全部文件的 chunk 哈希顺序表**去重**后的集合 ;
        三 , 本版本的 versionId .
        去重后的集合供登记"这些 chunk 属于本版本"时使用 ;
        若不先去重 , 同一个 chunk 被本版本的多个文件共用时会重复登记 .
        **本接口除这两个组件外不再收任何参数** :
        备份目标根路径 ( targetPath ) 由本版本自己持有 ,
        它在版本创建时即随其一同落库 ,
        因为一个版本备份的是哪棵树 , 自其诞生起就是确定的事实 .
        依据 : "versionEngine.generateVersion(repoId) 不只是分配了versionId ,
                同时也查repoId在数据库中Repo的targetPath 将其 写入了数据库中的version部分 ,
                所以 version.initBackUp() 这个接口 不需要传入参数" ;
               "现在 version的 initBackUp接口, 直接需要 chunkFileSys作为 参数" .
        **它不需要任何状态检查** :
        备份的对象永远是一个刚刚建出来的新版本 ,
        不存在"对某个已完成的历史版本再备份一次"这种路径 ,
        故无须一个"是否允许写入"的状态位去挡它 .
        原话 : "Version也不需要 isWritable这个状态了" .
        **备份失败 , 这个版本便不存在** :
        建记录 , 写引用 , 写元信息 , 全在一个事务之内 ;
        失败则整体回滚 , 库里不会留下半个版本 .
        原话 : "只要Version存在于数据库中 , 那么其一定是完整的 ,
                不可能出现幽灵Version , 到时候 会让 事务来实现这个 ,
                只要备份失败那么直接回滚 , 不需要留下幽灵Version" .
    */
    public BackUpSummary backUp(Path chunkRepoPath,
            ChunkCacheSnapshot snapshot,
            ChunkRefWriter refWriter) throws java.io.IOException {
        throw new UnsupportedOperationException("版本备份实现待补");
    }

    /* 组件释意 :
        一次备份的汇总结果 .
    */
    /* 影射的数据 :
        一 , 本版本全部文件各自用到的 chunk 哈希顺序表 , 与其内部身份 .
        二 , 本版本全部文件的 chunk 哈希顺序表去重后的集合 .
        三 , 本版本的 versionId .
    */
    /* 拥有的状态 :
        无 . 不可变值对象 .
    */
    /* 职责和边界 :
        1. 只承载一次备份的产出 , 供调用方转交持久化层统一落库 .
        2. 边界 : 不触碰数据库与内存缓存 . 它只是数据的搬运 ,
           真正改写缓存的动作由 Repo 完成 .
    */
    public record BackUpSummary(List<FileRef> fileRefs, List<String> chunkHashList, Long versionId) {
    }


    /* 职责实现 :
        实现Version承诺的 将Version整体还原到指定路径下 .(需要Repo调用和协助)
    */
    /* 接口释意 :
        输入还原输出目录 , 以及本 Repo 的 chunk 仓库路径 .
    */
    /* 接口职责 :
        整体还原的编排 : 第一步输出本版本的文件夹结构 ;
        第二步逐个输出本版本内的文件 , 文件依其相对路径在已输出的文件夹结构中定位 ;
        第三步在全部文件写入完毕之后 , 恢复各文件夹的属性 .
        **chunk 仓库路径由调用方传入** , 交给各 File ,
        由它们自行依 chunk 哈希顺序表读出内容并写出 .
        本版本自身不持有该路径 , 故须由调用方把它传进来 .
        原话 : "最好的方法是让 chunk文件仓库路径被 chunkFileSys持有" ;
               "如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" .
        **本接口为 public , 但只能经由其所有者 Repo 调用** :
        外部不得绕过 Repo 直接使用本类做任何事 .
        原话 : "repo承诺的还原和备份version的 接口实现 应该是 调用 versionEngine加载version ,
                versionEngine的 loadVersion(Long versionId) 会返回 Version实例 ,
                然后 repo调用Version提供的 备份.initBackUp() 和 还原 restoreTo() 实现的" .
        **它不需要检查"这个版本是否已初始化"** :
        凡是能被还原的版本 , 都来自数据库 ;
        而**只要一个 Version 存在于数据库中 , 它就一定是完整的** ,
        不存在半截的版本 , 也不存在幽灵版本 .
        原话 : "只要Version存在于数据库中 , 那么其一定是完整的 ,
                不可能出现幽灵Version , 到时候 会让 事务来实现这个 ,
                只要备份失败那么直接回滚 , 不需要留下幽灵Version" .
    */
    public void restoreTo(Path targetPath, Path chunkRepoPath)
            throws java.io.IOException {
        Objects.requireNonNull(targetPath, "targetPath");
        Objects.requireNonNull(chunkRepoPath, "chunkRepoPath");
        java.nio.file.Files.createDirectories(targetPath);
        if (folderStructure != null) {
            folderStructure.outPutFolderStructureTo(targetPath);
        }
        for (File file : files) {
            file.outPutFileToFolder(targetPath, chunkRepoPath);
        }
        if (folderStructure != null) {
            folderStructure.outPutFolderMetaData(targetPath);
        }
    }

    /* 职责实现 :
        销毁本版本 , 使其不再是一个历史版本 . (在Repo调用下)
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        **本接口是"伪实现"** :
        它不亲自去删除任何一行数据 , 而是先在自己身上打一个待删除的标记 ,
        再由一次持久化写回 , 让持久化层扫描到这个标记 , 真正清除本版本的元信息 .
        原话 : "version.removeSelf(); 的实现机制应该同理" ;
               "其实现 其实是伪实现 , 是其内部做一个标记 , isRemoved , repository.saveRepo();
                这个接口内部会扫描这个标记 , 如果 isRemoved=true , 那么其就会将整个repo的全部数据删除掉" .
        **它与 Repo.removeSelf 是同一个机制 , 只是粒度不同** :
        Repo 的标记落在 repo 上 , 触发的是整个仓库的级联清除 ;
        本版本的标记落在 version 上 , 触发的是本版本元信息的清除 .
        **本方法由 Mapper 在删除版本时调用** :
        Version 的生命周期归持久化层管 , 本类不自行决定自己的生死 .
        **它同样不自行从数据库中删除自己的记录** ,
        那是持久化层的职责 ; 本方法只打标记 , 并清空内存中持有的元信息 .
        **本方法要清除的数据 , 精确到这四样** :
        一 , **本版本在表1 中的全部行** ( chunkHash-versionId ) ;
        二 , **本版本的全部 File 记录** ;
        三 , **本版本的 FolderStructure 记录** ;
        四 , **本版本自身的记录** ( versionId , generateTime 等 ) .
        原话 : "其删除删除职责 应该更具体 , 是删除 chunkHash-versionId 和 file 以及
                folderStruction 以及自身的 信息 versionId , generateTime 以及 等等的信息" .
        **它不删除 chunk 文件** :
        chunk 文件是整个 repo 共用的 , 同一份内容在多个版本间只有一份 ;
        本版本消失 , 只意味着它不再需要那些 chunk ,
        至于那些 chunk 是否已无人需要 , 要问全表才知道 .
        那件事归 Repo .
        原话 : "而不包括 删除 chunk 文件" .
        **本方法为 public , 但只能由 Mapper 调用** . 同 removeSelf 的调用者约束 .
    */
    public void removeSelf() {
        /* 一 , 打标记 . 本版本自此进入待删除状态 .
           随后的持久化写回会扫描到这个标记 , 并据此真正清除本版本的元信息 :
           它的全部 File , 它的 FolderStructure , 以及它自身的记录 . */
        this.isRemoved = true;
        /* 二 , 清空本版本在内存中持有的元信息 :
           它的文件夹结构 , 它的全部文件 .
           这些数据自此不再有用 , 留着只会占内存 . */
        this.folderStructure = null;
        this.files = List.of();
    }

    /* 职责实现 :
        暴露本版本是否已被标记为待删除 .
    */
    /* 接口释意 :
        无输入 , 输出是否已标记待删除 .
    */
    /* 接口职责 :
        供外部与持久化层查知本版本是否已进入待删除状态 .
        该标记在 removeSelf 被调用时置下 , 在真正的元信息清除完成后 ,
        持久化层会把这一行本身也一并删除 .
    */
    public boolean isRemoved() {
        return isRemoved;
    }

}
