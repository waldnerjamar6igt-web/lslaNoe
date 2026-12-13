package com.lsla.lslanoe.Domain.repository;

import com.lsla.lslanoe.Domain.repository.chunk.ChunkManager;
import com.lsla.lslanoe.Domain.repository.metainfo.File;
import com.lsla.lslanoe.Domain.repository.metainfo.FolderStructure;
import com.lsla.lslanoe.Domain.repository.metainfo.TargetTreeScanner;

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
        它是**chunk 文件仓库的数据库操作抽象层** ( ChunkManager ) ,
    备份与还原时由调用方递入 ,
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
    三 , **一个待删除标记** ( isRemoved ) : 那是"伪删除"的凭据 ,
        详见 removeSelf .
*/
/* 职责和边界 :
    配合 Repo 的 chunk 行 , 利用 Version 自身的数据 , 将 repo的历史形态 还原到 指定路径下 .

    边界 :
    1. 只使用内存中已加载的元信息完成还原 , 还原过程中不回查数据库 .
    2. 只读自己 repo 的 chunk 行 , 只写输出目录 , 不触碰备份目标路径 .
    3. **本类不管理任何其他组件的生命周期** :
       备份与还原所需的 chunkManager , 身份快照 , 全部以参数形式临时借入 ,
       本类既不创建它们 , 也不销毁它们 , 更不替它们决定生死 ;
       那些组件的生命周期 , 在 Mapper 装配本实例之时便已决定 .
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
        将来由 QueryEngine 承担 ;
        本类那些 getter 只是**为持久化层**而设 ,
        不是给外部看的窗口 .
        原话 : "目前还不需要查看Version的具体信息的纯读操作 ,
                后面如果用户需要的话 就让 QueryEngine去实现即可" .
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
    private LoadScope loadedScope = LoadScope.IDENTITY;

    /* 本版本是否已被标记为待删除 . 这是"伪删除"的凭据 :
       它先落在这个字段上 , 再由持久化层的写回动作扫描并真正清除本版本的元信息 .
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
        **返回 null 是一个有意义的答案 , 不是缺失** :
        它表示本版本备份的是一个**单个文件** , 而非一棵目录树 .
        那时版本的全部数据就是 files 里那一个文件 , 其相对路径为空 .
        还原与落库都靠这条判断分别处置两种形态 .
        **面向使用者的只读查询 , 目前不需要** :
        版本的具体信息该由谁呈现 , 是查询侧的职责 ,
        将来由 QueryEngine 承担 , 不由本类开一个对外的查询口 .
        原话 : "目前还不需要查看Version的具体信息的纯读操作 ,
                后面如果用户需要的话 就让 QueryEngine去实现即可" .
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
        将来由 QueryEngine 承担 , 不由本类开一个对外的查询口 .
        原话 : "目前还不需要查看Version的具体信息的纯读操作 ,
                后面如果用户需要的话 就让 QueryEngine去实现即可" .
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
            二 , **逐文件备份** : 对每个 File 调 initBackUp(source , chunkManager) ,
                源路径一律是 备份目标根.resolve(该文件的相对路径) ;
                各 File 在此过程中**直接把 chunk 字节新增进库**
                ( 不去重 , 由数据库的"先到者定内容"裁决 ) ,
                并把自己的 chunkHashList 与内部身份填进自身 ;
            三 , **内存暂存本次备份的引用** :
                本阶段暂存的, 就是各 File 身上已经定下的两样东西 ——
                    chunkHash-versionId      ( 该版本用到了哪些 chunk = 各文件 chunkHashList 的并集 )
                    chunkHash-intnlFileId    ( 每个 chunk 归属哪个内部文件身份 = 各文件的 intnlFileId )
                它们留在 File 里 , 不在本类另设一份平行副本 ;
                真正的落库由 Mapper.save(version) 依 getFiles() 读出后写入 .
        **本接口不写元信息** : 它只造出内存里那份全貌 ;
        版本的元信息 , 以及上面那两张引用表的落库 , 归 Mapper.save(version) .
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
        java.nio.file.Path targetRoot = requireInitializedTarget();

        /* 一 , 扫描 : 产出本版本的全貌 . */
        TargetTreeScanner.ScanResult scanned = scanTargetTree(targetRoot, versionId, repoId);
        fill(scanned.folderStructure(), scanned.files());

        /* 二 , 逐文件备份 : 切分 , 把 chunk 字节新增进库 , 定下内部身份 .
           本阶段单线程顺序执行 —— 并发不在本阶段的要求之内 . */
        for (File file : files) {
            java.nio.file.Path source = targetRoot.resolve(file.getRelativePath());
            file.initBackUp(source, chunkManager);
        }

        /* 三 , 本实例自此装满了内容 : chunk 顺序表与内部身份都已在各 File 身上 ,
           故它就是 CONTENT 档 —— 落库与还原都够用 . */
        this.loadedScope = LoadScope.CONTENT;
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
        文件型 Repo 传 <指定位置>/<原文件名> ( 见 Repo.resolveOutputRoot ) .
        本版本不知道 RepoType , 也不需知道 —— 形态信息全在自身元信息里 .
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
