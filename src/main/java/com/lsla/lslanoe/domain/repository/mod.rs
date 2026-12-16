// 包释意 :
//    **数据是什么形状** —— 两个业务对象与它们的元信息件 , 都住在这里 .
//    它是领域层里唯一"不认识端口"的一块 :
//    mapper 依赖它 , 它不依赖 mapper ; 依赖方向由此单向 .
//
//    **包内的划分 ( 按对象 , 不按技术)** :
//        一 , **repo/**     —— Repo 与它的状态类型 ( PathStatus / PathStatusChange ) 、
//             运行时异常 、 以及装配门 RepoFactory .
//        二 , **version/**  —— Version 与装配门 VersionFactory .
//        三 , **chunk/**    —— chunk **内容**的读写端口 ( ChunkManager ) 与内容哈希 .
//        四 , **metainfo/** —— 版本的元信息件 : 文件夹结构 、 文件 、 目标树扫描 ,
//             以及切点判定与文件身份生成 .
//
//    **两个贯穿性纪律** :
//        一 , **业务对象只持有"影射的数据"** , 不持有没有必要的"管理者" .
//            被解散的 chunk 管理器与状态组件 , 其职责要么回到业务对象自身 ,
//            要么化为无状态的静态工具 .
//            **Repo 与 Version 都不持有任何 mapper** , 也不收临时注入的协作者 ;
//            落库一律由编排方经 mapper 上对应的接口完成 .
//            原话 : "不需要chunkManager这些东西本质上 , Version和Repo内部只需要持有影射的数据即可" .
//        二 , **每个接口都写明它是否处在竞写一致性问题上 ,
//            以及它涉及的是哪一部分数据的原子性** :
//            这是本包对每个业务对象的公共要求 , 详见各组件的"一致性"一节 .
//            原话 : "我觉得整个项目每个 业务对象的 接口 注释都必须 明确一下 ..." .
//
//    **关于实例化 ( 包级私有构造器与装配门)** :
//        **Repo 与 Version 的实例只由 domain.mapper 的实现产出** .
//        二者的构造器是**包级私有**的 —— 只有同包的代码能 `new` 它们 ;
//        而包结构重排后 mapper 住在另一个包 , 故装配门必须跟着对象走 :
//            repo/RepoFactory       —— newRepo / newRepoForCleanChunk
//            version/VersionFactory —— newVersion ( 三档 ) / newVersionForGenerate
//        这两个类的静态方法是 public 的 ( 包外的 mapper 实现调得到 ) ,
//        而**构造器仍然藏着** —— 于是"绕不过这道门"是编译期事实 , 不是约定 .
//        原话 : "repo和version都必须通过mapper组件来实例化" .
//
//    **关于载入** :
//        **同一个 Version 按用例分档载入 , 装多少由接口名显式声明** :
//        getVersionIdentity ( 只装身份 ) / getVersionMetaInfo ( 再装结构与文件元信息 ) /
//        getVersionForRestore ( 装齐 , 含 chunk 顺序表 ) .
//        三者返回的都是 Version —— 差别在装进来的数据量 ;
//        装得不够时 , 需要更多数据的动作会当场失败 ,
//        而不是拿一份残缺的实例静悄悄做错事 .

pub mod others;
pub mod repo;
pub mod version;
