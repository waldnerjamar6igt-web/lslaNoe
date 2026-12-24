#![allow(
    non_snake_case,
    non_camel_case_types,
    non_upper_case_globals,
    unused_variables
)]
// 组件释意 :
//    **串行全流程用例** : 用真实 SQLite 持久化实现 ( sqliteMapper 与 sqliteChunkManager ) ,
//    在一个线程里把已落地的五个用例按真实次序跑一遍 ——
//    建仓库 → 备份 → 备份第二版 → 还原 → 删一个版本 → 删整个仓库 .
//
//    它回答的问题不是"某个方法对不对" , 而是"这些用例接起来跑 , 数据库里的行
//    与内存里的对象是否仍然自洽" :
//    建立 / 写入 / 载入 / 读取 / 删除 之间有没有互相拆台的地方 .
//
// 一致性 :
//    本用例不测并发 : 全程单线程 , 正是"串行状况" .
//
// 职责实现 :
//        串行跑完五个已落地用例 , 并在每一步核对库里的行 .
//
//
// 接口职责 :
//        一 , generateRepo : 分配 id , init 认下目标 , 落行 ;
//        二 , backUpRepo : 建版本 , 逐文件切分入库 , 落版本元信息与两张引用表 ;
//        三 , 再备份一版 , 使"删一个版本不该影响另一个"成为可验证的事实 ;
//        四 , restoreVersionTo : 只按 versionId 载入还原档版本并写出内容 ;
//        五 , removeVersion : 删版本行与表1，并在同一事务内清理因此变成无头的 chunk 与表2 身份标记；
//           仍被其他版本引用的 chunk 与身份标记必须留着 ;
//        六 , removeRepo : 连 chunk 与身份标记一并清空 .
//
//
// ---- 目标 : 一个含子目录与两个文件的目录 ----
//
// ---- 用例一 : generateRepo ----
//
// ---- 用例二 : backUpRepo ( 第一版 ) ----
//
// ---- 用例二 ( 第二版 ) ----
//
// 改动过的 a.txt 切成新 chunk , 未改动的 sub/b.txt 必须复用同一块 ——
//           这正是"跨版本按内容去重"应当在串行流程里表现出来的样子 .
//
// 三块 : 旧 a.txt 的块 ( 还被第一版引用着 , 不能删 ) ,
//           新 a.txt 的块 , 以及两版共用那块 sub/b.txt .
//           复用没有额外产生字节 —— 共用的那块只有一份 .
//
// ---- 用例三 : restoreVersionTo ( 还原第一版 ) ----
//
// ---- 用例三 ( 还原第二版 , 验证内容确实不同 ) ----
//
// ---- 用例四 : removeVersion ( 删第一版 ) ----
//
// 这条最容易漏 : repo 行里存着"名下有哪些版本" ,
//           删掉一个版本后那份列表也必须跟着少一项 ,
//           否则 loadRepos 会把一个已删除的版本 id 又交回来 .
//
// ---- 用例五 : removeRepo ( 删整个仓库 ) ----
//
// 职责实现 :
//        单文件 repo 的串行全流程 : 建 → 备份 → 还原 → 删 .
//
//
// 接口职责 :
//        单文件目标是"目标树退化成只有根"的那种形态 :
//        它没有文件夹结构 , 唯一那个文件的相对路径为空 .
//        这条路径只有真跑一遍扫描与还原才验得出来 ——
//        备份时源路径为 目标根.resolve("") , 还原时落点同样是 还原根.resolve("") .
//
//
// 职责实现 :
//        验证嵌套目录树 + 只读目录能完整还原 .
//
//
// 接口职责 :
//        还原的次序是"先建目录 → 再写文件 → 最后恢复目录属性" .
//        若把恢复目录属性提前 , 一个只读目录会挡住它下面文件的写入 .
//        本用例造一个 r-xr-xr-x 的目录 , 里面仍有文件 ——
//        这是那条例子的判别性构造 .
//
//
// 收尾 : 把两侧的只读目录都放开 , 否则临时目录删不掉 .
//
// 职责实现 :
//        验证权限位与修改时间随还原一并恢复 .
//
//
// 接口职责 :
//        File 备份时记下原文件属性 , 还原时据以恢复 ;
//        若这一步没做 , 还原出来的文件就是"内容对、属性不对" ——
//        对可执行文件而言 , 那就等于还原失败 .
//
//
// 职责实现 :
//        验证目标在备份途中消失时 , 备份必须失败而不是产出空版本 .
//
//
// 接口职责 :
//        备份的目标是一个会动的活物 ;
//        它若在扫描时已不在 , 就该当场失败 ——
//        而不是落下一个没有内容的版本 .
//
//
// 关键 : 失败的备份**不得留下幽灵版本** .
//           契约是"回滚则库里不曾有过它" —— 一旦回滚没生效 ,
//           库里就会留下一个只有 id 而没有内容的版本 ,
//           而它看起来仍是"一个版本" .
//
// 职责实现 :
//        验证 generateRepo 造出的 repo 可以正常维护状态 .
//
//
// 接口职责 :
//        状态维护依赖 targetPath —— 那正是 init 填进去的 ;
//        故它检验的是"init 之后的对象确实可用" , 而不只是字段被赋了值 .
//
//
// 落库的是本层新装载的那个 Repo , 不是上面这个 ;
//           故要验证"库里记下了新状态" , 而不是查手里这个实例 .
//
// 职责实现 :
//        验证跨多个 chunk 的大文件能逐字节还原 .
//
//
// 接口职责 :
//        切分是流式的 : 窗口满了就强切 , 切完把余量左移 .
//        这套搬运最容易错的就是"余量"与"窗口边界" ,
//        而小文件只有一块 , 根本走不到那条路 ——
//        故这里造一个远大于最大块长的文件 ,
//        备份再还原 , 逐字节比对 .
//
//
// 职责实现 :
//        验证内容相同的两个文件 , 其 chunk 只存一份 .
//
//
// 接口职责 :
//        上游不做内存去重 , 两个文件都会把同一块写一遍 ;
//        去重发生在库侧 ( insert-or-ignore ) .
//        故断言 : 字节只有一份 , 而表1 里两个版本引用同一块 .
//
//
// 职责实现 :
//        验证删版本留下的孤儿 chunk , 能被无头 chunk 清理收回 .
//
//
// 接口职责 :
//        用例四有意不删 chunk 文件与身份标记 , 于是它们会变成孤儿 ;
//        本用例验证那条回收链路真的连得上 :
//        删掉唯一引用它们的版本之后 , 清理应当把它们收干净 .
//
//
// 职责实现 :
//        验证两个仓库互不干涉 : 删掉其中一个 , 另一个仍可还原 .
//
//
// 接口职责 :
//        chunk 文件与表2 均按 repoId 分区 , 故"删 A"不该动到 B 的文件与版本 .
//        这是分区设计唯一真正被验证的地方 —— 单仓库用例永远看不出来 .
//
//
// 职责实现 :
//        验证删掉一个版本之后 , 另一个版本仍能完整还原 .
//
//
// 接口职责 :
//        这是"删版本不碰 chunk 文件与身份标记"的直接后果 :
//        两版共用的那块 chunk 必须还在 ,
//        否则删掉旧版就会把新版要用的内容一起抽走 .
//
//
// 职责实现 :
//        验证 repo 落行后能被重新载入 , 且载入的实例仍可用来备份 .
//
//
// 接口职责 :
//        "假持有"的兑现 : 载回来的 repo 带着目标路径与版本 id 列表 ,
//        凭它就能继续走备份用例 , 不必再查一遍库 .
//
//
// 凭载入的实例继续备份 , 应得到第二个版本 .
//
// 职责实现 :
//        验证删掉整个仓库之后 , 任何载入都应失败而不是返回残骸 .
//
//
// 接口职责 :
//        行已经没了 ; 此时再按 id 载入 , 必须明确报错 ——
//        静默返回一个空壳会让上层以为版本还在 .
//
//
// ======================================================================
//       假的持久化：Mapper 保存 repo/version 行、表1/表2/状态行；chunk 文件由独立的 ChunkManager 保存。
//       它只实现本用例真正走到的路径 , 其余一律抛异常 ——
//       以免"看起来实现了"却藏着没被走到的行为 .
//       ======================================================================
//
// 一条 repo 行 .
//
// 一条 version 行 : 元信息 + 全部 file ( 含 chunk 顺序表与内部身份 ) .
//
// 一个真实 SQLite Mapper .
//
// 这里要调假库自己的两个观察方法 , 故用具体类型而非接口 .
//
// versionId -> chunkHash
//
// chunkHash -> intnlFileId
//
// 表2 的行必须知道属于哪个 repo —— 否则清理时无法只取本 repo 的身份行 .
//           真实库里它是表的一个外键列 .
//
// ---- repo ----
//
// 无头清理（removeVersion 内）：Mapper 清除表2 命中行；chunk 内容由 ChunkManager 在同一事务中删除。
//
// ---- version ----
//
// 生成必须走 GENERATED 装配口 , 并把库里已有的历史身份识别表交出 ——
//               这正是"声明式装载 chunk 侧数据"的那一步 .
//
// 本仓库全历史里 , 每块 chunk 命中过哪些内部身份 —— 表2 读出来的形状 .
//
// 只装基本字段 : 版本 id 的引用有意不装 ( 见 Mapper 契约 ) .
//
// 表2 先到者定身份 , 后来者不改 —— 正是数据库侧的 insert-or-ignore .
//
// ---- 删除 ----
//
// 无头清理的装载：交出 chunkHashsOfRepo（表1 去重）与 chunkHashOfRepoHistory（表2 去重）的 Repo，chunksWaitingDlt 初始为空。
//
// 历史集合：Mapper 从表2（chunkHash-intnlFileId）忽略 intnlFileId 去重装载 chunkHashOfRepoHistory。
//
// removeVersion 先删 version 行与表1 中属于它的行，再在同一事务内清理因此变成无头的 chunk 与表2 身份行；仍被其他版本引用的保留。
//
// ---- 其余 ----
//
// **事务必须真的回滚**：契约说"提交则是完整版本，回滚则不曾存在"。
//           回滚必须同时恢复 Mapper 数据与 ChunkManager 的 chunk 内容，
//           否则失败留下的幽灵版本或孤立 chunk 永不会被发现。
//
// SQLite chunk 仓库（Infru::mapper::sqliteChunkManager）：以 repoId 分区存放 chunk 内容，并实现读写、删除及输出接口。
//
// 表1 由 Mapper 维护；清理时用于生成 chunkHashsOfRepo（当前引用基准）。
//
// **必须是并发结构** : 版本备份时各文件由多线程并发写块 ,
//           用 HashMap 会丢块 ( 甚至死循环 ) —— 而那种错在用例里表现为"少了几块" ,
//           看起来像切分出了问题 , 极难追 .
//
// 职责实现 :
//        验证**首次备份**: 没有任何历史身份可识别 , 每个文件的内部身份取自身 fileId ,
//        且 chunk 引用清单 ( 表1 ) 就是本版本真正用到的那些块 .
//
//
// 接口职责 :
//        首次备份是身份识别的基准点 ;
//        若这一步就"认出"了什么 , 后面所有身份都是错的 .
//
//
// 职责实现 :
//        验证**跨版本的文件历史身份识别**: 同一文件小幅改动后再备份 ,
//        第二版应认出第一版的内部身份 , 而不是当成新文件 .
//
//
// 接口职责 :
//        这是整个用例二 新增能力的正题 :
//        内容演进但多数块不变时 , 两版应共享同一个 intnlFileId ;
//        若认不出 , 历史身份就永远接不上 , 表2 也就只是逐版重复登记 .
//        同时验证**表2 只登记一次**: 先到者定身份 , 后到者不改 .
//
//
// **必须写成多块** : 单块文件的切点只有"到文件尾"这一个 ,
//           改动一个字节就换掉整块 , 命中率非 0 即 100% ——
//           那种文件本就不可能被投票认出 , 也就测不出本用例要测的东西 .
//           这里写 ~4MB ( 目标块长 256KB ) , 改动末尾 200 字节只影响最后一块 .
//
// 只改末尾 : 少量块变化 , 其余块原样 —— 命中率应远超一半 .
//
// 本用例的备份 / 还原 / 删版本调用由 CommandService 按门锁规则取锁并释放；用例串行执行 .

#[path = "../../domain/repository/testSupport.rs"]
mod testSupport;

use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use lslaNoe::error::error;
use lslaNoe::module::Core::applicationService::commandService::{self, commandPorts};
use lslaNoe::module::Core::applicationService::lock::repoLockManager;
use lslaNoe::module::Core::domain::mapper::chunkManager;
use lslaNoe::module::Core::domain::mapper::commandMapper;
use lslaNoe::module::Core::domain::mapper::queryMapper;
use lslaNoe::module::Core::domain::repository::repo::pathStatus;
use lslaNoe::module::Core::domain::repository::repo::pathStatusChange;
use lslaNoe::module::Core::domain::repository::repo::repoType;
use lslaNoe::module::Core::Infru::system::time::parseRfc3339;
use testSupport::{sqliteChunkManager, sqliteMapper};

fn harness() -> (
    Arc<sqliteChunkManager>,
    sqliteMapper,
    commandPorts<sqliteMapper, sqliteMapper, Arc<sqliteChunkManager>, repoLockManager>,
) {
    let (mapper, chunks) = testSupport::newSqlitePair("flow");
    let layer = commandPorts::new(
        mapper.clone(),
        mapper.clone(),
        chunks.clone(),
        repoLockManager::new(),
        testSupport::tempDir("flow-chunks"),
    );
    (chunks, mapper, layer)
}

/* 职责实现 :
    串行跑完五个已落地用例，并在每一步核对库里的行。
*/
#[test]
fn 串行跑完五个用例() {
    let (chunks, mapper, mut layer) = harness();

    let target = testSupport::tempDir("flow-target");
    fs::write(target.join("a.txt"), "hello").unwrap();
    fs::create_dir(target.join("sub")).unwrap();
    fs::write(target.join("sub/b.txt"), "world!").unwrap();

    /* ---- 用例一：generateRepo ---- */
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    assert!(repo > 0);
    let detail =
        lslaNoe::module::Core::applicationService::queryService::getRepo(&mapper, repo).unwrap();
    assert_eq!(detail.summary.targetPath.as_deref(), Some(target.as_path()));
    assert_eq!(
        detail.summary.repoType.as_deref(),
        Some(repoType::directory.name())
    );
    assert!(testSupport::hasRepo(&mapper, repo));

    /* ---- 用例二：backUpRepo（第一版） ---- */
    let v1 = commandService::backUpRepo(&mut layer, repo).unwrap();
    assert!(testSupport::hasVersion(&mapper, v1));
    assert_eq!(testSupport::versionFiles(&mapper, v1).len(), 2);
    assert_eq!(chunks.bytesOfRepo(repo).unwrap().len(), 2);
    assert!(!testSupport::table1OfVersion(&mapper, v1).is_empty());
    assert!(!testSupport::table2Keys(&mapper).is_empty());

    /* ---- 用例二（第二版） ---- */
    fs::write(target.join("a.txt"), "hello again").unwrap();
    let v2 = commandService::backUpRepo(&mut layer, repo).unwrap();
    assert!(testSupport::hasVersion(&mapper, v2));
    let shared: HashSet<String> = testSupport::table1OfVersion(&mapper, v1)
        .intersection(&testSupport::table1OfVersion(&mapper, v2))
        .cloned()
        .collect();
    assert_eq!(shared.len(), 1);
    assert_eq!(chunks.bytesOfRepo(repo).unwrap().len(), 3);

    /* ---- 用例三：restoreVersionTo（还原第一版） ---- */
    let out = testSupport::tempDir("flow-restore");
    commandService::restoreVersionTo(&mut layer, v1, &out).unwrap();
    assert_eq!(fs::read_to_string(out.join("a.txt")).unwrap(), "hello");
    assert_eq!(fs::read_to_string(out.join("sub/b.txt")).unwrap(), "world!");

    /* ---- 用例三（还原第二版，验证内容确实不同） ---- */
    let out2 = testSupport::tempDir("flow-restore2");
    commandService::restoreVersionTo(&mut layer, v2, &out2).unwrap();
    assert_eq!(
        fs::read_to_string(out2.join("a.txt")).unwrap(),
        "hello again"
    );

    /* ---- 用例四：removeVersion（删第一版，并同事务清理无头 chunk） ---- */
    let v2Hashes = testSupport::table1OfVersion(&mapper, v2);
    commandService::removeVersion(&mut layer, v1).unwrap();

    assert!(!testSupport::hasVersion(&mapper, v1));
    assert!(!testSupport::repoVersionIds(&mapper, repo)
        .unwrap()
        .contains(&v1));
    assert!(testSupport::hasVersion(&mapper, v2));
    assert!(testSupport::table1OfVersion(&mapper, v1).is_empty());
    assert_eq!(testSupport::table1OfVersion(&mapper, v2), v2Hashes);
    let chunksAfter: HashSet<String> = chunks.bytesOfRepo(repo).unwrap().keys().cloned().collect();
    assert_eq!(chunksAfter, v2Hashes);
    let table2After: HashSet<String> = testSupport::table2Keys(&mapper);
    assert_eq!(table2After, v2Hashes);

    /* ---- 用例五：removeRepo（删整个仓库） ---- */
    commandService::removeRepo(&mut layer, repo).unwrap();
    assert!(!testSupport::hasRepo(&mapper, repo));
    assert_eq!(testSupport::countVersions(&mapper), 0);
    assert!(chunks.bytesOfRepo(repo).unwrap().is_empty());
    assert!(testSupport::table2Keys(&mapper).is_empty());
    assert!(testSupport::table1Keys(&mapper).is_empty());
    assert_eq!(testSupport::countRepos(&mapper), 0);

    fs::remove_dir_all(&target).unwrap();
    fs::remove_dir_all(&out).unwrap();
    fs::remove_dir_all(&out2).unwrap();
}

/* 职责实现 :
    单文件 repo 的串行全流程：建 → 备份 → 还原 → 删。
*/
#[test]
fn 单文件repo的串行流程() {
    let dir = testSupport::tempDir("flow-single");
    let file = dir.join("notes.txt");
    fs::write(&file, "single file content").unwrap();

    let (chunks, mut mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &file).unwrap();
    let detail =
        lslaNoe::module::Core::applicationService::queryService::getRepo(&mapper, repo).unwrap();
    assert_eq!(
        detail.summary.repoType.as_deref(),
        Some(repoType::file.name())
    );

    let v = commandService::backUpRepo(&mut layer, repo).unwrap();
    let loaded = mapper.getVersionForRestore(v).unwrap();
    assert!(loaded.getFolderStructure().unwrap().is_none());
    let files = loaded.getFiles().unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].getRelativePath(), Path::new(""));
    assert!(!files[0].getChunkHashList().is_empty());

    let out = dir.join("restored.txt");
    commandService::restoreVersionTo(&mut layer, v, &out).unwrap();
    assert_eq!(fs::read_to_string(&out).unwrap(), "single file content");

    commandService::removeVersion(&mut layer, v).unwrap();
    assert!(!testSupport::hasVersion(&mapper, v));
    fs::remove_dir_all(&dir).unwrap();
}

/* 职责实现 :
    验证嵌套目录树 + 只读目录能完整还原。
*/
#[test]
fn 只读目录下的文件仍能还原() {
    let target = testSupport::tempDir("flow-ro");
    let sub = target.join("locked");
    fs::create_dir(&sub).unwrap();
    fs::write(sub.join("inner.txt"), "inside").unwrap();
    testSupport::setPermsString(&sub, "r-xr-xr-x");

    let (chunks, mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let v = commandService::backUpRepo(&mut layer, repo).unwrap();

    let out = testSupport::tempDir("flow-ro-out");
    commandService::restoreVersionTo(&mut layer, v, &out).unwrap();

    assert_eq!(
        fs::read_to_string(out.join("locked/inner.txt")).unwrap(),
        "inside"
    );
    assert_eq!(testSupport::permsString(&out.join("locked")), "r-xr-xr-x");

    /* 收尾：把两侧的只读目录都放开，否则临时目录删不掉。 */
    testSupport::setPermsString(&out.join("locked"), "rwxr-xr-x");
    testSupport::setPermsString(&target.join("locked"), "rwxr-xr-x");
    fs::remove_dir_all(&target).unwrap();
    fs::remove_dir_all(&out).unwrap();
}

/* 职责实现 :
    验证权限位与修改时间随还原一并恢复。
*/
#[test]
fn 还原恢复权限与修改时间() {
    let target = testSupport::tempDir("flow-meta");
    let f = target.join("run.sh");
    fs::write(&f, "#!/bin/sh\necho hi\n").unwrap();
    testSupport::setPermsString(&f, "rwxr-x---");
    let mtime = parseRfc3339("2020-01-02T03:04:05Z");
    filetime::set_file_mtime(
        &f,
        filetime::FileTime::from_system_time(
            lslaNoe::module::Core::Infru::system::time::toSystemTime(mtime),
        ),
    )
    .unwrap();

    let (chunks, mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let v = commandService::backUpRepo(&mut layer, repo).unwrap();

    let out = testSupport::tempDir("flow-meta-out");
    commandService::restoreVersionTo(&mut layer, v, &out).unwrap();
    let restored = out.join("run.sh");

    assert_eq!(testSupport::permsString(&restored), "rwxr-x---");
    let restoredMtime = lslaNoe::module::Core::Infru::system::time::fromSystemTime(
        fs::metadata(&restored).unwrap().modified().unwrap(),
    );
    assert_eq!(restoredMtime, mtime);
    fs::remove_dir_all(&target).unwrap();
    fs::remove_dir_all(&out).unwrap();
}

/* 职责实现 :
    验证目标在备份途中消失时，备份必须失败而不是产出空版本。
*/
#[test]
fn 目标消失后备份必须失败() {
    let target = testSupport::tempDir("flow-vanish");
    fs::write(target.join("a.txt"), "abc").unwrap();

    let (chunks, mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    fs::remove_dir_all(&target).unwrap();

    assert!(matches!(
        commandService::backUpRepo(&mut layer, repo),
        Err(error::backupPathUnreachable(_))
    ));
    assert_eq!(testSupport::countVersions(&mapper), 0);
}

/* 职责实现 :
    验证 generateRepo 造出的 repo 可以正常维护状态。
*/
#[test]
fn init之后的状态维护可用() {
    let target = testSupport::tempDir("flow-status");
    let (chunks, mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    assert_eq!(
        commandService::maintainRepoPathStatus(&mut layer, repo).unwrap(),
        pathStatusChange::unchanged
    );
    fs::remove_dir_all(&target).unwrap();
    assert_eq!(
        commandService::maintainRepoPathStatus(&mut layer, repo).unwrap(),
        pathStatusChange::becameUnreachable
    );
    assert_eq!(
        testSupport::pathStatusOf(&mapper, repo),
        Some(pathStatus::unreachable)
    );
}

/* 职责实现 :
    验证跨多个 chunk 的大文件能逐字节还原。
*/
#[test]
fn 大文件跨多块还原后逐字节一致() {
    let target = testSupport::tempDir("flow-big");
    let big = testSupport::randomBytes(2_500_000, 7);
    fs::write(target.join("big.bin"), &big).unwrap();

    let (chunks, mut mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let v = commandService::backUpRepo(&mut layer, repo).unwrap();

    let loaded = mapper.getVersionForRestore(v).unwrap();
    let chunks = loaded.getFiles().unwrap()[0].getChunkHashList().len();
    assert!(chunks > 1, "2.5MB 应切成多块，实际 {chunks}");

    let out = testSupport::tempDir("flow-big-out");
    commandService::restoreVersionTo(&mut layer, v, &out).unwrap();
    assert_eq!(fs::read(out.join("big.bin")).unwrap(), big);
    fs::remove_dir_all(&target).unwrap();
    fs::remove_dir_all(&out).unwrap();
}

/* 职责实现 :
    验证内容相同的两个文件，其 chunk 只存一份。
*/
#[test]
fn 相同内容的两文件共用一块chunk() {
    let target = testSupport::tempDir("flow-dup");
    fs::write(target.join("x.txt"), "same content").unwrap();
    fs::write(target.join("y.txt"), "same content").unwrap();

    let (chunks, mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let v = commandService::backUpRepo(&mut layer, repo).unwrap();

    assert_eq!(chunks.bytesOfRepo(repo).unwrap().len(), 1);
    assert_eq!(testSupport::table1OfVersion(&mapper, v).len(), 1);
    assert_eq!(testSupport::versionFiles(&mapper, v).len(), 2);
    fs::remove_dir_all(&target).unwrap();
}

/* 职责实现 :
    验证删版本留下的孤儿 chunk，在同一事务中随 removeVersion 一并清理收回。
*/
#[test]
fn 删版本留下的孤儿chunk在同事务被清理收回() {
    let target = testSupport::tempDir("flow-gc");
    fs::write(target.join("a.txt"), "hello").unwrap();

    let (chunks, mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let v = commandService::backUpRepo(&mut layer, repo).unwrap();
    assert_eq!(chunks.bytesOfRepo(repo).unwrap().len(), 1);

    commandService::removeVersion(&mut layer, v).unwrap();
    assert!(!testSupport::hasVersion(&mapper, v));
    assert!(chunks.bytesOfRepo(repo).unwrap().is_empty());
    assert!(testSupport::table2Keys(&mapper).is_empty());
    fs::remove_dir_all(&target).unwrap();
}

/* 职责实现 :
    验证两个仓库互不干涉：删掉其中一个，另一个仍可还原。
*/
#[test]
fn 删掉一个仓库不影响另一个仓库() {
    let a = testSupport::tempDir("flow-a");
    fs::write(a.join("a.txt"), "repo A").unwrap();
    let b = testSupport::tempDir("flow-b");
    fs::write(b.join("b.txt"), "repo B").unwrap();

    let (chunks, mapper, mut layer) = harness();
    let repoA = commandService::generateRepo(&mut layer, &a).unwrap();
    let repoB = commandService::generateRepo(&mut layer, &b).unwrap();
    let va = commandService::backUpRepo(&mut layer, repoA).unwrap();
    let vb = commandService::backUpRepo(&mut layer, repoB).unwrap();

    commandService::removeRepo(&mut layer, repoA).unwrap();

    assert!(!testSupport::hasRepo(&mapper, repoA));
    assert!(testSupport::hasRepo(&mapper, repoB));
    assert!(testSupport::hasVersion(&mapper, vb));
    assert!(!testSupport::hasVersion(&mapper, va));

    let out = testSupport::tempDir("flow-b-out");
    commandService::restoreVersionTo(&mut layer, vb, &out).unwrap();
    assert_eq!(fs::read_to_string(out.join("b.txt")).unwrap(), "repo B");
    fs::remove_dir_all(&a).unwrap();
    fs::remove_dir_all(&b).unwrap();
    fs::remove_dir_all(&out).unwrap();
}

/* 职责实现 :
    验证删掉一个版本之后，另一个版本仍能完整还原。
*/
#[test]
fn 删掉一个版本后另一个版本仍可还原() {
    let target = testSupport::tempDir("flow-del-one");
    fs::write(target.join("keep.txt"), "shared content").unwrap();

    let (chunks, mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let v1 = commandService::backUpRepo(&mut layer, repo).unwrap();
    let v2 = commandService::backUpRepo(&mut layer, repo).unwrap();

    commandService::removeVersion(&mut layer, v1).unwrap();

    let out = testSupport::tempDir("flow-del-one-out");
    commandService::restoreVersionTo(&mut layer, v2, &out).unwrap();
    assert_eq!(
        fs::read_to_string(out.join("keep.txt")).unwrap(),
        "shared content"
    );
    assert_eq!(chunks.bytesOfRepo(repo).unwrap().len(), 1);
    fs::remove_dir_all(&target).unwrap();
    fs::remove_dir_all(&out).unwrap();
}

/* 职责实现 :
    验证 repo 落行后能被重新载入，且载入的实例仍可用来备份。
*/
#[test]
fn 载入的repo带着目标与版本列表() {
    let target = testSupport::tempDir("flow-load");
    fs::write(target.join("a.txt"), "abc").unwrap();

    let (chunks, mapper, mut layer) = harness();
    let created = commandService::generateRepo(&mut layer, &target).unwrap();
    let v1 = commandService::backUpRepo(&mut layer, created).unwrap();

    let loaded = mapper.listRepos().unwrap();
    assert_eq!(loaded.len(), 1);
    let reloaded = &loaded[0];
    assert_eq!(reloaded.getTargetPath(), Some(target.as_path()));
    assert_eq!(reloaded.getVersionIds(), &[v1]);

    let v2 = commandService::backUpRepo(&mut layer, reloaded.getRepoId()).unwrap();
    assert!(testSupport::hasVersion(&mapper, v2));
    fs::remove_dir_all(&target).unwrap();
}

/* 职责实现 :
    验证删掉整个仓库之后，任何载入都应失败而不是返回残骸。
*/
#[test]
fn 删掉仓库后再载入必须失败() {
    let target = testSupport::tempDir("flow-gone");
    fs::write(target.join("a.txt"), "abc").unwrap();

    let (chunks, mut mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let v = commandService::backUpRepo(&mut layer, repo).unwrap();
    commandService::removeRepo(&mut layer, repo).unwrap();

    assert!(matches!(
        mapper.getVersionForRestore(v),
        Err(error::illegalState(_))
    ));
    assert!(mapper.listRepos().unwrap().is_empty());
    fs::remove_dir_all(&target).unwrap();
}

/* 职责实现 :
    验证**首次备份**：没有任何历史身份可识别，每个文件的内部身份取自身 fileId，
    且 chunk 引用清单（表1）就是本版本真正用到的那些块。
*/
#[test]
fn 首次备份的身份等于文件自身身份() {
    let target = testSupport::tempDir("identity-first");
    fs::write(target.join("a.txt"), "alpha-content").unwrap();

    let (chunks, mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let versionId = commandService::backUpRepo(&mut layer, repo).unwrap();

    let files = testSupport::versionFiles(&mapper, versionId);
    let a = &files[0];
    assert_eq!(a.intnlFileId, Some(a.fileId));
    let t1 = testSupport::table1OfVersion(&mapper, versionId);
    assert!(!t1.is_empty());
    let t2: HashSet<String> = testSupport::table2Keys(&mapper);
    assert_eq!(t1, t2);
    fs::remove_dir_all(&target).unwrap();
}

/* 职责实现 :
    验证**跨版本的文件历史身份识别**：同一文件小幅改动后再备份，
    第二版应认出第一版的内部身份，而不是当成新文件。
*/
#[test]
fn 内容演进的文件沿用上一版的内部身份() {
    let target = testSupport::tempDir("identity-evolve");
    let file = target.join("doc.txt");
    let mut body = String::new();
    for i in 0..60_000 {
        body.push_str(&format!("line-{i}-{}\n", "x".repeat(40)));
    }
    fs::write(&file, &body).unwrap();

    let (chunks, mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let first = commandService::backUpRepo(&mut layer, repo).unwrap();
    let firstFile = testSupport::versionFiles(&mapper, first).remove(0);

    let modified = format!(
        "{}{}\n",
        &body[..body.len() - 200],
        "TAIL-CHANGED-".repeat(10)
    );
    fs::write(&file, modified).unwrap();

    let second = commandService::backUpRepo(&mut layer, repo).unwrap();
    let secondFile = testSupport::versionFiles(&mapper, second).remove(0);

    assert_ne!(firstFile.fileId, secondFile.fileId);
    assert_eq!(firstFile.intnlFileId, secondFile.intnlFileId);
    let table2Value = testSupport::table2FirstIntnlFileId(&mapper).unwrap();
    assert_eq!(firstFile.intnlFileId, Some(table2Value));
    fs::remove_dir_all(&target).unwrap();
}

/* 职责实现 :
    验证 generateVersion 装载 repo 当前全部 chunkHash 关联与历史身份识别表；
    已知 chunk 在 File.initBackUp 中不再写入临时目录。
*/
#[test]
fn 生成版本装载repo已有chunk哈希并跳过重复落盘() {
    let target = testSupport::tempDir("flow-existing-chunks");
    fs::write(target.join("keep.txt"), "shared content").unwrap();

    let (_chunks, mut mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let v1 = commandService::backUpRepo(&mut layer, repo).unwrap();
    let repoChunkHashes = testSupport::table1OfVersion(&mapper, v1);
    assert!(!repoChunkHashes.is_empty());

    let mut v2 = mapper.generateVersion(repo).unwrap();
    assert_eq!(v2.getChunkHashsOfRepo(), &repoChunkHashes);
    assert!(!v2.getIdentityVerification().is_empty());

    let chunkRoot = testSupport::tempDir("flow-v2-chunks");
    v2.initBackUp(&chunkRoot).unwrap();
    let tempFolder = v2.getTempChunkFolderPath();
    assert!(tempFolder.is_dir());
    assert_eq!(fs::read_dir(&tempFolder).unwrap().count(), 0);
    fs::remove_dir_all(&chunkRoot).unwrap();
    fs::remove_dir_all(&target).unwrap();
}

/* 职责实现 :
    验证 chunk 文件删除只归 ChunkManager：
    直接调用 Mapper.removeRepo 不碰 chunk 文件；调用 ChunkManager.removeRepoChunks 才删除。
*/
#[test]
fn 删除repo的chunk文件只归chunkManager负责() {
    let target = testSupport::tempDir("flow-chunk-owner");
    fs::write(target.join("a.txt"), "hello").unwrap();

    let (chunks, mut mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    let repoId = repo;
    commandService::backUpRepo(&mut layer, repoId).unwrap();
    assert!(!chunks.bytesOfRepo(repoId).unwrap().is_empty());

    mapper.removeRepo(repoId).unwrap();
    assert!(!chunks.bytesOfRepo(repoId).unwrap().is_empty());

    chunks.removeRepoChunks(repoId).unwrap();
    assert!(chunks.bytesOfRepo(repoId).unwrap().is_empty());
    fs::remove_dir_all(&target).unwrap();
}

#[test]
fn 仓库不存在时备份返回repoNotFound() {
    let (_chunks, mapper, mut layer) = harness();
    let err = commandService::backUpRepo(&mut layer, 999_999_999).unwrap_err();
    assert_eq!(err.code(), lslaNoe::error::errorCode::repoNotFound);
    assert_eq!(err.effect(), lslaNoe::error::failureEffect::noNewVersion);
    assert_eq!(testSupport::countVersions(&mapper), 0);
}

#[test]
fn 路径状态缓存不可达时备份返回backupPathUnreachable() {
    let target = testSupport::tempDir("flow-unreachable");
    let (_chunks, mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    fs::remove_dir_all(&target).unwrap();
    assert_eq!(
        commandService::maintainRepoPathStatus(&mut layer, repo).unwrap(),
        pathStatusChange::becameUnreachable
    );
    let err = commandService::backUpRepo(&mut layer, repo).unwrap_err();
    assert!(matches!(err, error::backupPathUnreachable(_)));
    assert_eq!(err.code(), lslaNoe::error::errorCode::backupPathUnreachable);
    assert_eq!(err.effect(), lslaNoe::error::failureEffect::noNewVersion);
    assert_eq!(testSupport::countVersions(&mapper), 0);
}

#[test]
fn 扫描根被替换为特殊文件时返回backupPathUnreachable() {
    let target = testSupport::tempDir("flow-fifo");
    let (_chunks, mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();
    fs::remove_dir_all(&target).unwrap();
    let status = std::process::Command::new("mkfifo").arg(&target).status();
    if !status.map(|s| s.success()).unwrap_or(false) {
        println!("环境不支持 mkfifo，跳过该场景");
        return;
    }
    let err = commandService::backUpRepo(&mut layer, repo).unwrap_err();
    assert!(matches!(err, error::backupPathUnreachable(_)));
    assert_eq!(err.code(), lslaNoe::error::errorCode::backupPathUnreachable);
    assert_eq!(err.effect(), lslaNoe::error::failureEffect::noNewVersion);
    assert_eq!(testSupport::countVersions(&mapper), 0);
    fs::remove_file(&target).unwrap();
}

#[test]
fn 子目录无读权限时备份返回backupSourceUnreadable() {
    use std::os::unix::fs::PermissionsExt;

    let target = testSupport::tempDir("flow-unreadable-sub");
    let sub = target.join("sub");
    fs::create_dir(&sub).unwrap();
    fs::write(sub.join("b.txt"), "world!").unwrap();
    let (_chunks, mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();

    fs::set_permissions(&sub, fs::Permissions::from_mode(0o000)).unwrap();
    let result = commandService::backUpRepo(&mut layer, repo);
    fs::set_permissions(&sub, fs::Permissions::from_mode(0o755)).unwrap();

    let err = result.unwrap_err();
    assert_eq!(
        err.code(),
        lslaNoe::error::errorCode::backupSourceUnreadable
    );
    assert_eq!(err.effect(), lslaNoe::error::failureEffect::noNewVersion);
    let failedPath = err.failedPath().unwrap().to_path_buf();
    assert!(
        failedPath == sub || failedPath.starts_with(&sub),
        "failedPath={failedPath:?}"
    );
    assert!(err
        .chain()
        .any(|e| e.downcast_ref::<std::io::Error>().is_some()));
    assert_eq!(testSupport::countVersions(&mapper), 0);
    fs::remove_dir_all(&target).unwrap();
}

#[test]
fn 临时chunk根目录不可写时返回backupStorageUnavailable() {
    use std::os::unix::fs::PermissionsExt;

    let target = testSupport::tempDir("flow-storage-ro");
    fs::write(target.join("a.txt"), "hello").unwrap();
    let readonlyCache = testSupport::tempDir("flow-readonly-cache");
    let (_chunks, mapper, mut layer) = harness();
    layer.tempChunkRoot = readonlyCache.clone();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();

    fs::set_permissions(&readonlyCache, fs::Permissions::from_mode(0o555)).unwrap();
    let result = commandService::backUpRepo(&mut layer, repo);
    fs::set_permissions(&readonlyCache, fs::Permissions::from_mode(0o755)).unwrap();

    let err = result.unwrap_err();
    assert_eq!(
        err.code(),
        lslaNoe::error::errorCode::backupStorageUnavailable
    );
    assert!(err.failedPath().is_some());
    assert_eq!(err.effect(), lslaNoe::error::failureEffect::noNewVersion);
    assert_eq!(fs::read_dir(&readonlyCache).unwrap().count(), 0);
    assert_eq!(testSupport::countVersions(&mapper), 0);
    fs::remove_dir_all(&target).unwrap();
    fs::remove_dir_all(&readonlyCache).unwrap();
}

#[test]
fn 扫描根目录无读权限时备份返回backupSourceUnreadable() {
    use std::os::unix::fs::PermissionsExt;

    let target = testSupport::tempDir("flow-unreadable-root");
    fs::write(target.join("b.txt"), "world!").unwrap();
    let (_chunks, mapper, mut layer) = harness();
    let repo = commandService::generateRepo(&mut layer, &target).unwrap();

    fs::set_permissions(&target, fs::Permissions::from_mode(0o000)).unwrap();
    let result = commandService::backUpRepo(&mut layer, repo);
    fs::set_permissions(&target, fs::Permissions::from_mode(0o755)).unwrap();

    let err = result.unwrap_err();
    assert_eq!(
        err.code(),
        lslaNoe::error::errorCode::backupSourceUnreadable
    );
    assert_eq!(err.effect(), lslaNoe::error::failureEffect::noNewVersion);
    let failedPath = err.failedPath().unwrap().to_path_buf();
    assert!(
        failedPath == target || failedPath.starts_with(&target),
        "failedPath={failedPath:?}"
    );
    assert!(err
        .chain()
        .any(|e| e.downcast_ref::<std::io::Error>().is_some()));
    assert_eq!(testSupport::countVersions(&mapper), 0);
    fs::remove_dir_all(&target).unwrap();
}

#[test]
fn 数据库父目录为普通文件时打开报backupStorageUnavailable() {
    use lslaNoe::module::Core::Infru::mapper::sqliteStore;

    let base = testSupport::tempDir("flow-db-parent-file");
    let blocker = base.join("notDir");
    fs::write(&blocker, b"file").unwrap();
    let dbPath = blocker.join("sub").join("db.sqlite");
    let result = sqliteStore::open(&dbPath);

    let err = match result {
        Ok(_) => panic!("预期打开失败"),
        Err(err) => err,
    };
    assert_eq!(
        err.code(),
        lslaNoe::error::errorCode::backupStorageUnavailable
    );
    assert!(err.failedPath().is_some());
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn 自动备份数据库父目录为普通文件时打开报backupStorageUnavailable() {
    use lslaNoe::module::autoBackup::Infru::sqlite::store::AutoBackupStore;

    let base = testSupport::tempDir("flow-auto-db-parent-file");
    let blocker = base.join("notDir");
    fs::write(&blocker, b"file").unwrap();
    let dbPath = blocker.join("sub").join("auto.sqlite");
    let result = AutoBackupStore::open(&dbPath);

    let err = match result {
        Ok(_) => panic!("预期打开自动备份数据库失败"),
        Err(err) => err,
    };
    assert_eq!(
        err.code(),
        lslaNoe::error::errorCode::backupStorageUnavailable
    );
    assert_eq!(err.failedPath(), dbPath.parent());
    fs::remove_dir_all(&base).unwrap();
}

#[test]
fn 嵌套开启事务报internal且原事务可回滚() {
    let (_chunks, mut mapper, _layer) = harness();
    commandMapper::beginTransaction(&mut mapper).unwrap();
    let err = commandMapper::beginTransaction(&mut mapper).unwrap_err();
    assert_eq!(err.code(), lslaNoe::error::errorCode::internal);
    commandMapper::rollbackTransaction(&mut mapper).unwrap();
    assert_eq!(testSupport::countVersions(&mapper), 0);
}
