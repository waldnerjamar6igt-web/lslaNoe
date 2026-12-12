package com.lsla.lslanoe.Domain.Repo;

import com.lsla.lslanoe.Domain.Persistence.Repository;
import com.lsla.lslanoe.Domain.Repo.Enum.VersionState;
import com.lsla.lslanoe.Domain.Repo.Version;

import java.nio.file.Path;
import java.util.List;
import java.util.Map;

/* 组件释意 :
    Version 生命周期 管理组件 .
    它是 **repo 的逻辑语义空间内 , Version 的生命周期管理者** ,
    与 Repo , Version 同处一个包 .
    原话 : "首先得设计 repo这个包 , 这个包就是整个 逻辑语义空间 ,
            里面组件主要包括repo和version , 这两个是很重要的业务对象" ;
           "versionEngine是为了管理version的生命周期的子组建" .
    它负责 Version 的**全部生命周期动作** : 创建 , 懒加载 , 卸载 .
    原话 : "Version这个对象的 生命周期比较复杂 , 我认为需要 组建来管理Version的生命周期 ,
            包括 创建 , 懒加载 , 只读加载(此时Version不允许写操作) , 和 卸载 ,
            这些内容不能直接交给Repo管理 , 应该 创建一个 子组件 VersionEngine 来进行管理 ,
            其 持有 Version 本体 , 职责就是 创建 Version , 加载(将数据库中的持久化Version)实例化到内存中供给操作 ,
            供给Repo取出Version的引用 , 加载只读Version ,
            卸载 Version(将对于Version的更改写入数据库 , 并且 销毁对于 自身也就是VersionEngine对于Version应用的持有)" .

    **创建 , 加载 , 卸载是三件分开的事** :
    一 , **创建** ( generateVersion ) : 只在数据库中建立记录 , 预分配 versionId ,
        并写入该 Repo 的备份目标路径 , **不加载** . 返回 versionId .
    二 , **加载** ( loadVersion ) : 把数据库中的 Version
        实例化到内存 , 返回其引用 . 由调用方显式发起 .
    三 , **卸载** ( unLoadVersion ) : 把内存中 Version 的变更**持久化到数据库** ,
        随后销毁对它的持有 .
    备份流程即依此三步 :
        generateVersion -> loadVersion -> Version.initBackUp -> unLoadVersion .
    **本组件不再提供只读加载** :
    Version 的状态只有"未初始化"与"已初始化"两个 ,
    只读与否不再由版本自身记录 , 而是由**用哪种场合加载它**来决定 ;
    而一个版本一旦完成备份 , 其元信息便不再变化 ,
    还原只是读取它 , 无需另设一个"只读"状态来维护 .
    依据 : "versionEngine不需要实现Version的只读 加载了 ,
            version也不需要拥有 只读的状态 , 其只要 初始化或者未初始化状态即可" .
    原话 : "versionEngine的generateVersion(RepoId) ... 其职责是 操作数据库 ,
            在数据库中生成未初始化的Version , 完成versionId的预先分配 ... ;
            .generateVersion(RepoId) 应该返回 versionId , 此时versionEngine只是在数据库中创建 ,
            不对其进行加载 , 要求 调用者必须手动 调用
            VersionEngine.loadVersion(repoId,versionId)进行加载 ;
            .loadVersion()接口 返回Version的引用 , 这时候Repo可以 调用Version提供的 initBackUp() ;
            .initBackUp()不做数据库的写入 , 将Version备份产生的数据的持久化到数据库
            由 versionEngine.unLoadVersion(repoId) 实现" .
    **它是全体 Repo 共用的一个组件 , 不是每个 Repo 各持一份** .
    但共用的前提是**严格隔离** : 本组件的每一个接口都要求调用方显式给出 repoId ,
    本组件据此确保每个 Repo 只能加载 , 卸载 , 只读加载**属于自己的** Version ,
    使 Repo 之间互不知晓对方的存在 , 互不看见对方的 Version .
    原话 : "需要描述的是 versionEngine 这里不是一个单例 , 所有repo公用一个 versionEngine ,
            但是versionEngine应该通过接口参数 确保 每个repo只能加载 和 卸载 以及 只读加载 属于自己的 version ,
            让 repo 之间不知道 其他repo及其version的存在" .
    隔离由两处共同保证 :
    一 , **版本记录以 repoId 为归属** . 数据库中每个 Version 都记着它属于哪个 repo ,
        任何按 versionId 的读取 , 都必须同时校验该 version 确实属于所给的 repoId ,
        否则视为"该 repo 下不存在此版本" ;
    二 , **内存中的持有按 repoId 分区** . 本组件持有的是"每个 repo 至多一个 Version" ,
        而非"全局至多一个 Version" . 不同 repo 的 Version 各自独立 ,
        一个 repo 的加载与卸载不会牵动另一个 repo .
*/
/* 影射的数据 :
    一 , 通往持久化数据的通道 .
        即创建 Version , 读取 Version , 把 Version 的变更写回数据库所依赖的抽象层 .
    二 , 当前在内存中持有的 Version , **按 repoId 分区** .
        即 repoId -> 该 repo 当前所持的 Version . 同一个 repo 至多持有一个 ,
        不同 repo 各自独立 .
        原话 : "Version在内存中的实例会占用大量的内存 , 故此分离 , 只有在需要的时候才将其实例化
                对其进行操作 , 操作结束后一定要调用卸载函数对其进行持久化卸载和销毁" .
        **注意** : 在数据库中创建了 Version ( generateVersion ) ,
        并不等于内存里就有了它 . 创建只落库 , 加载才入内存 ;
        二者之间隔着一次显式的 loadVersion 调用 .
*/
/* 拥有的状态 :
    各 repo 当前所持 Version 的状态 . 即 VersionState 所述的三个阶段之一 .
    本组件依据它决定放行哪些操作 , 并在装载与卸载之间保证状态与实际一致 .
*/
/* 职责和边界 :
    1. 创建 Version : 在数据库中建立一条 Version 记录 , 预分配其 versionId ,
       并写入该 Repo 的备份目标路径 , 该记录处于未初始化状态 .
       **只操作数据库 , 不加载 , 返回 versionId** .
    2. 懒加载 Version : 把数据库中持久化的 Version 实例化到内存中 , 持有其引用 ,
       返回给调用方 .
    3. 卸载 Version : 把内存中 Version 的变更**持久化到数据库** , 并销毁对它的持有 .
    4. 供给 Version 的引用 : 让 Repo 取得当前所持 Version .
    5. 删除 Version : 删除一段历史 , 并交还该版本曾占用的 chunk 哈希清单 .
    7. **驱动 Version 的状态迁移** : 本组件是 Version 生命周期的唯一管理者 ,
       故状态迁移 ( 置可写 / 置只读 / 标记初始化 / 填充 / 清空 ) 一律由本组件发起 .
       Version 与本组件同处 Domain.Repo 包 , 这些状态迁移方法因此可以 package-private ;
       但它们现为 public , 是因为本类的构造与持久化层的装配也需要触达 ,
       故以 public 加调用者约束的方式表达 , 其调用者只有本组件 .
    **本组件不提供备份与还原接口** : 那两者是 Version 自身的行为 ,
    由 Repo 取得 Version 实例后直接调用 .
    边界 :
    1. **本组件是 Version 生命周期的唯一管理者** . 外部不得绕过本组件持有或操作 Version .
    2. **所有接口都以 repoId 为第一参数** , 以此确保跨 repo 的隔离 :
       一个 repo 无法加载 , 卸载 , 或只读加载另一个 repo 的 Version ;
       它甚至无法得知另一个 repo 有哪些 Version .
    3. **本组件不提供备份与还原接口** . 备份与还原是 Version 自身的行为 ,
       由 Repo 取得 Version 实例后 , 直接调用其 initBackUp 或 restoreTo 完成 .
       原话 : "versionEngine不应该提供对于version的备份和还原接口 ,
              repo承诺的还原和备份version的 接口实现 应该是 调用 versionEngine加载version ,
              versionEngine的 loadVersion(Long versionId) 会返回 Version实例 ,
              然后 repo调用Version提供的 备份.initBackUp() 和 还原 restoreTo() 实现的" .
       本组件只管 Version 的生命周期 : 创建 , 加载 , 只读加载 , 卸载 , 删除 .
    4. **Version 的创建只能经由本组件** . 持久化层 ( Repository ) 只是操作数据的抽象工具 ,
       它虽提供"建记录 + 分配 id"这一项底层操作 , 但由本组件调用 .
       原话 : "repository这个组件不负责创建 version , 本质上其只是操作数据的抽象工具 .
              version的创建必须通过versionEngine进行" .
       理由 : Version 的生命周期由本组件统一管理 ,
       若持久化层能直接造出 Version , 就等于开了一条绕过生命周期管理的旁路 ,
       会出现无人持有 , 无人卸载 , 无人写回的 Version .
       **创建只落库 , 不入内存** : 创建后的 Version 记录处于未初始化状态 ,
       必须再经一次显式的 loadVersion 才会有实例 .
    5. 本组件不认识 RepoManageEngine , 不管理 Repo 的生命周期 .
    6. 本组件不分配 repoId ; repoId 由 Repository 分配 , 由调用方给出 .
    7. **本组件不持有任何 per-Repo 的部件** , 故可由全体 Repo 共用 ;
       尤其它不持有 chunk 引用关系管理组件 , 因为那按 repoId 分区 , 每个 repo 各有一套 .
    8. **本组件不负责备份与还原的内容** . 它只管 Version 的生命周期 ;
       备份如何切分 , 还原如何输出 , 都是 Version 自身的职责 .
    9. **本组件不扫描目标树** . 扫描是 Version 的静态方法 ,
       它不依赖任何实例状态 , 故由 Version 自己承担 .
    10. **本组件承担 Version 的持久化** : 备份产生的一切数据 ,
        由本组件在卸载时落库 . Version 自身不写数据库 .
        原话 : ".initBackUp()不做数据库的写入 , 将Version备份产生的数据的持久化到数据库
                由 versionEngine.unLoadVersion(repoId) 实现" .
        理由 : 备份的产出是一批"尚未落库"的数据 ,
        若在备份过程中就写库 , 一旦后续的缓存刷新失败 ,
        库里就留下一个与 chunk 仓库不一致的版本 ;
        分开之后 , 卸载时才统一落库 , 内存与数据库的边界因而清晰 .
*/
/* 组件释意 :
    单个 repo 当前所持 Version 的记录 .
    它把"这个 repo 持有哪个 Version , 它处于什么状态"收在一处 ,
    使 VersionEngine 的其余部分不必各自维护这些过程状态 .
    放在本包内 , 与 VersionEngine 同包 , 是因为它直接触碰 Version 的内部状态 .
    **它只记录内存中的持有** : 数据库里已经存在却尚未加载的 Version ,
    不在本记录之内 —— 那种 Version 此刻没有实例 , 无从记录状态 .
*/
/* 影射的数据 :
    当前所持的 Version , 以及它的状态 .
*/
/* 拥有的状态 :
    所持 Version 的状态 .
*/
/* 职责和边界 :
    1. 记录当前所持 Version 与其状态 , 并在移交引用时一并交出 .
    2. 边界 : 不做任何业务动作 , 只承载状态 .
*/
class VersionSlot {

    /* 当前所持的 Version . 未持有时为 null . */
    private Version version;

    /* 所持 Version 的状态 . 未持有时无意义 . */
    private VersionState state;

    /* 职责实现 :
        持有一个 Version 并标记其状态 .
    */
    /* 接口释意 :
        输入 Version 与其状态 .
    */
    /* 接口职责 :
        记录当前所持的 Version 及其状态 . 重复持有时视作无效 .
        本方法只在**加载**时调用 . 在数据库中创建 Version 不经过本方法 ,
        因为那时尚无实例 .
    */
    void hold(Version version, VersionState state) {
        if (this.version != null) {
            return;
        }
        this.version = version;
        this.state = state;
    }

    /* 职责实现 :
        取得所持的 Version .
    */
    /* 接口释意 :
        无输入 , 输出所持的 Version .
    */
    /* 接口职责 :
        供 VersionEngine 在移交引用时使用 . 未持有时返回 null .
    */
    Version version() {
        return version;
    }

    /* 职责实现 :
        取得所持 Version 的状态 .
    */
    /* 接口释意 :
        无输入 , 输出状态 .
    */
    /* 接口职责 :
        供 VersionEngine 决定放行哪些操作 . 未持有时返回 null .
    */
    VersionState state() {
        return state;
    }

    /* 职责实现 :
        释放所持的 Version .
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        结束本组件对 Version 的持有 , 使其可以被回收 .
        本版本在数据库中的记录并不因此消失 , 那是 Repository 的职责 .
    */
    void release() {
        this.version = null;
        this.state = null;
    }

}

public class VersionEngine {

    /* 各 repo 当前所持 Version 的记录 . 以 repoId 为键 , 实现跨 repo 的隔离 . */
    private final Map<Long, VersionSlot> slots = new java.util.concurrent.ConcurrentHashMap<>();

    /* 持久化抽象层 . 本组件的一切持久化动作都经由它 . */
    private final Repository repository;

    /* 职责实现 :
        构造一个 Version 生命周期管理组件 .
    */
    /* 接口释意 :
        输入持久化抽象层 .
    */
    /* 接口职责 :
        把本组件与持久化层绑定 . 本组件**不持有任何 repo 专属的状态** ,
        它的全部状态都以 repoId 为键分区存放 , 故可由全体 Repo 共用 .
    */
    public VersionEngine(Repository repository) {
        this.repository = java.util.Objects.requireNonNull(repository, "repository");
    }

    /* 职责实现 :
        取得某个 repo 当前所持 Version 的槽位 , 必要时新建 .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        各 repo 的持有状态彼此独立 : 一个 repo 的槽位被创建或释放 , 都不影响其他 repo .
    */
    private VersionSlot slotOf(Long repoId) {
        return slots.computeIfAbsent(repoId, id -> new VersionSlot());
    }

    /* 职责实现 :
        在数据库中创建一个新的 Version 记录 , 预分配其 versionId ,
        并把该 Repo 的备份目标路径一并写入这条记录 .
        它**不加载**这个 Version .
    */
    /* 接口释意 :
        输入所属的 repoId , 输出新建 Version 的 versionId .
    */
    /* 接口职责 :
        **本接口只操作数据库** : 在数据库中建立一条 Version 记录 ,
        为其预分配 versionId , 并写入该 Repo 的 targetPath ,
        该记录此时处于**未初始化状态** .
        原话 : "versionEngine.generateVersion(repoId) 不只是分配了versionId ,
                同时也查repoId在数据库中Repo的targetPath 将其 写入了数据库中的version部分 ,
                所以 version.initBackUp() 这个接口 不需要传入参数" .
        **为什么目标路径在此时就写入** :
        一个版本备份的是哪棵树 , 自其诞生起就是确定的事实 .
        若等备份那一刻才去查 , 则"版本的身份"与"版本备份的内容"两件事
        被拆散到了两个时刻 , 版本记录在初生的那一瞬间便是不完整的 ;
        写入之后 , initBackUp 便不必再收任何参数 ,
        它所需的一切 , 版本自己都持有 .
        **本接口不加载这个 Version** :
        它返回 versionId , 调用者必须**手动**调用 loadVersion(repoId, versionId) 才能取得实例 .
        原话 : ".generateVersion(RepoId) 应该返回 versionId ,
                此时versionEngine只是在数据库中创建 , 不对其进行加载 ,
                要求 调用者必须手动 调用 VersionEngine.loadVersion(repoId,versionId)进行加载" .
        **为什么把加载与创建分开** :
        一 , 创建是一次性的数据库写入 , 加载是一次性的内存实例化 ,
            二者发生在备份流程的不同位置 , 本不该捆在一个接口里 ;
        二 , 分开之后 , "什么时候把一个版本装进内存"这件事由调用方显式决定 ,
            版本的生命周期因而清晰可见 .
        **这是 Version 创建的唯一路径** : 持久化层虽提供"建记录 + 分配 id"这一项底层操作 ,
        但由本组件调用 .
        原话 : "repository这个组件不负责创建 version , 本质上其只是操作数据的抽象工具 .
                version的创建必须通过versionEngine进行" .
        本接口只管"创建" , 不管"加载" , 更不管"备份" :
        备份是 Version 自身的行为 , 由 Repo 加载出实例后调用其 initBackUp 来完成 .
        失败场景 : 该 repo 已持有另一个 Version 时 , 视为无效 , 不重复创建 .
    */
    public Long generateVersion(Long repoId) {
        throw new UnsupportedOperationException("Version 创建实现待补");
    }

    /* 职责实现 :
        懒加载一个已存在的 Version , 并以可写状态提供给调用方 .
    */
    /* 接口释意 :
        输入所属的 repoId 与要加载的 versionId .
    */
    /* 接口职责 :
        把数据库中持久化的 Version 连同其文件夹结构 , 文件元信息与 chunk 顺序表一并实例化到内存 ,
        以可写状态持有于该 repo 的槽位中并返回其引用 .
        加载期间 , 内存中的元信息与数据库中的元信息同时存在 ,
        后续的还原与备份只依赖内存中的这一份 .
        **这是取得 Version 实例的唯一途径** :
        generateVersion 只在数据库中创建 , 不加载 ; 必须由调用方显式调用本接口 .
        原话 : "要求 调用者必须手动 调用 VersionEngine.loadVersion(repoId,versionId)进行加载 ,
                .loadVersion()接口 返回Version的引用 , 这时候Repo可以 调用Version提供的 initBackUp()" .
        **隔离** : 该 versionId 必须确实属于所给的 repoId , 否则视为不存在 .
        该 repo 已持有另一个 Version 时 , 视为无效 , 不重复加载 .
        失败场景 : 该 repo 下不存在该 versionId 时 , 抛出运行时异常 , 不返回 null .
    */
    public Version loadVersion(Long repoId, Long versionId) {
        throw new UnsupportedOperationException("Version 懒加载实现待补");
    }

    /* 职责实现 :
        取得某个 repo 当前所持 Version 的引用 .
    */
    /* 接口释意 :
        输入所属的 repoId .
    */
    /* 接口职责 :
        取得**已经加载进内存**的那个 Version 的引用 .
        **本接口不加载** : 若该 repo 当前没有持有 Version , 返回 null ;
        它绝不会为了回答这个问题而去数据库取一个出来 .
        加载是 loadVersion 的事 , 二者不可混同 .
        该 repo 未持有 Version 时返回 null .
        **隔离** : 只能取得自己那个 repo 的 Version , 取不到别的 repo 的 .
    */
    public Version getVersion(Long repoId) {
        throw new UnsupportedOperationException("Version 引用获取实现待补");
    }

    /* 职责实现 :
        取得某个 repo 当前所持 Version 的状态 .
    */
    /* 接口释意 :
        输入所属的 repoId .
    */
    /* 接口职责 :
        供调用方判断当前所持 Version 是否允许写入 .
        该 repo 未持有 Version 时返回 null .
    */
    public VersionState getVersionState(Long repoId) {
        throw new UnsupportedOperationException("Version 状态获取实现待补");
    }

    /* 职责实现 :
        卸载某个 repo 当前所持的 Version , 并把其变更写回数据库 .
    */
    /* 接口释意 :
        输入所属的 repoId .
    */
    /* 接口职责 :
        **把内存中 Version 的变更持久化到数据库** , 使运行时状态与数据库状态保持一致 ,
        随后销毁对它的持有 , 结束其内存生命周期 .
        原话 : ".initBackUp()不做数据库的写入 , 将Version备份产生的数据
                (folderStruction , 所有files的基本信息 , 历史身份 , chunkHashOrderList)
                的持久化到数据库 由 versionEngine.unLoadVersion(repoId) 实现" .
        **持久化的内容** : 该版本的文件夹结构 , 全部文件的基本信息 ,
        文件的历史身份 ( fileId 与 intnlFileId ) , 以及各文件的 chunk 哈希顺序表 .
        这是懒加载机制的收尾 : 每个操作加载了 Version 之后 , 都必须卸载 ,
        否则 Version 会活过操作结束 , 造成严重的内存泄漏 ;
        而不卸载 , 备份产生的数据就永远留在内存里 , 没有进数据库 .
        **隔离** : 只卸载该 repo 自己的 Version , 不牵动其他 repo .
        失败场景 : 该 repo 没有 Version 处于持有状态时 , 算作幂等 , 不算失败 .
    */
    public void unLoadVersion(Long repoId) {
        throw new UnsupportedOperationException("Version 卸载实现待补");
    }

    /* 职责实现 :
        删除某个 repo 的一个 Version , 即删除一段历史 .
    */
    /* 接口释意 :
        输入所属的 repoId 与要删除的 versionId .
    */
    /* 接口职责 :
        删除该 Version 在数据库中的记录 , 并结束其内存生命周期 ,
        并**返回**该版本曾占用的 chunk 哈希清单 .
        原话 : "version被通过 versionEngine删除的时候 , 也应该传出 参数 versionId ,
                参数被传入 .removeCacheFresh() 里面 , 这个接口就 进行 维护 chunkHash - versionId ,
                也就是清除有对应的versionId的那些列" .
        删除分两步 :
        一 , 读出该 Version 在 chunk 引用关系表1 中所占的全部 chunk 哈希 ,
            并从数据库中删除该 Version 的元信息记录 , 结束其内存生命周期 ;
        二 , 令该版本自己打上待删除标记 , 并清空其在内存中持有的元信息 .
            真正的元信息清除 ( 它的 File , 它的 FolderStructure , 它自身的记录 ) ,
            由随后的持久化写回扫描该标记后完成 ;
        三 , 把 versionId 与读出的 chunk 哈希清单交还给调用方 ,
            由调用方 ( Repo ) 交给它自己那个 repo 的 chunk 引用关系管理组件 ,
            执行"清除表1 中命中该 versionId 的行"与"扫描并清除无头 chunk" .
        **为何不由本组件直接清理 chunk 引用** : 本组件是全体 Repo 共用的 ,
        而 chunk 引用关系表按 repoId 分区 , 每个 repo 各有一套 ;
        本组件若要直接清理 , 就得先知道该 repo 的引用表管理组件 ,
        那等于让一个共用组件持有 per-Repo 的部件 , 与"共用而不串味"的要求相悖 .
        故本组件只负责版本自身 , 把 chunk 引用的清理交回给持有它的那个 repo .
        **它也不负责"扫无头 chunk"** :
        那是一次触及表1 , 表2 与 chunk 仓库三者的全表扫描 ,
        涉及三者的原子性 , 归 Repo 编排 .
        原话 : "cleanHeadlessChunk 这个职责 应该 让 repo 去做 ,
                这个接口本质上有一定的竞写下的一致性问题 ,
                需要后面仔细斟酌一下 .
                这个 职责应该交给 涉及了 对于 chunkVersion引用表 ,
                历史身份标记表 , 以及chunk仓库的 数据原子性 ,
                所以交给repo 去实现这个接口比较好" .
        **隔离** : 只能删除属于该 repo 的 Version .
    */
    public List<String> removeVersion(Long repoId, Long versionId) {
        /* 一 , 取回该版本曾占用的 chunk 哈希清单 , 交还调用方 ,
           由调用方交给它自己那个 repo 的 chunk 引用关系管理组件去清 . */
        List<String> removedChunkHashes = repository.listChunkHashesOfVersion(repoId, versionId);

        /* 二 , 令该版本自己打上待删除标记 , 并清空其在内存中持有的元信息 .
           真正的元信息清除 , 由随后的持久化写回扫描该标记后完成 . */
        Version version = getVersion(repoId);
        if (version != null && versionId.equals(version.getVersionId())) {
            version.removeSelf();
            repository.refreshVersion(version);
        } else {
            /* 该版本当前未被加载 : 直接在数据库侧打标记并写回 . */
            repository.removeVersion(repoId, versionId);
        }

        /* 三 , 交还清单 . */
        return removedChunkHashes;
    }

}
