// 包释意 :
//    **版本元信息的构件** .
//    一个 Version 的"全貌"由两样东西构成 : 一棵 FolderStructure 与若干个 File ;
//    二者合起来 , 使该 Version 具备还原的能力 .
//    它们与产出它们的扫描器 , 以及它们各自的静态工具 , 都在本包 .
//    原话 : "folderStruction : data struction is a tree , every Node is a symbol of each folder ,
//            node have the folder's meta data . tree's struction and order are the folder's struction and order" .
//
//    **包内的组件** :
//        一 , **File** —— 单个文件的内存投影 , 也是备份动作的执行单元 .
//            切分与投票都是单个文件自己的事 , 故以本类的静态方法承载 .
//            原话 : "切分和投票的机制可以做成File的静态函数方法" .
//            **注意 : 投票目前还是未实现的存根** , 且它依赖的身份快照已被删除 ;
//            现阶段每个文件的内部身份直接取自身的 fileId .
//        二 , **FolderStructure** —— 文件夹结构的内存投影 . 它是一棵树 ,
//            每个节点各自持有自己的原文件属性 .
//        三 , **TargetTreeScanner** —— 目标树的遍历与装配 .
//            它是静态方法 : 扫描结果只依赖目标树与 versionId , 不依赖任何实例状态 .
//        四 , **ChunkBoundaryDetector** —— 内容定义切分的边界检测契约 .
//            本包只定契约 , 不规定使用哪一种滚动哈希算法 .
//        五 , **VoteCounter** —— 投票过程中的计票 .
//            它是单次投票的局部对象 , 由调用线程独占 , 不跨线程共享 .
//        六 , **FileIdGenerator** —— 文件身份的生成 .
//            依"当前时刻 + 相对路径"编码 , 无须向数据库取号 .
//
//    **本包的边界** :
//    1. **本包服务于 Version** ;
//       Repo 与 Version 共同需要的工具 , 归 chunk 包 .
//    2. **本包不写数据库 , 不认识 Repo** :
//       备份所需的资源经由参数借入 , 用完即弃 .
//       原话 : "file ... 其本质上不应该 持有 真正的缓存 ,
//               只有在其执行备份期间(切片,新增chunk入库,身份识别投票) 期间其短暂的 读入 cache" .
//    3. **本包的组件都是 Version 的子组件** ,
//       由 Version 调用 , 随 Version 的卸载或删除一并结束 .
//    4. **本包不持有任何跨用例的状态** :
//       文件身份快照 ( ChunkCacheSnapshot ) 已连同它的持有者一起删除 ;
//       本阶段的去重完全交给数据库的 insert-or-ignore .
//       原话 : "file 不进行自身的删除和销毁 , 其生命周期完全和version进行绑定" .

#[path = "chunkBoundaryDetector.rs"]
mod chunkBoundaryDetectorModule;
pub use chunkBoundaryDetectorModule::chunkBoundaryDetector;
#[path = "file.rs"]
mod fileModule;
pub use fileModule::file;
#[path = "fileIdGenerator.rs"]
mod fileIdGeneratorModule;
pub use fileIdGeneratorModule::fileIdGenerator;
#[path = "folderStructure.rs"]
mod folderStructureModule;
pub use folderStructureModule::folderStructure;
#[path = "rollingHashBoundaryDetector.rs"]
mod rollingHashBoundaryDetectorModule;
pub use rollingHashBoundaryDetectorModule::rollingHashBoundaryDetector;
#[path = "targetTreeScanner.rs"]
mod targetTreeScannerModule;
pub use targetTreeScannerModule::scanResult;
pub use targetTreeScannerModule::targetTreeScanner;
#[path = "voteCounter.rs"]
mod voteCounterModule;
pub(crate) use voteCounterModule::voteCounter;
