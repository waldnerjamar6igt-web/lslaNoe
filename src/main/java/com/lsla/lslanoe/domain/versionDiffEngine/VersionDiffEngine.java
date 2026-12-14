package com.lsla.lslanoe.domain.versionDiffEngine;

import com.lsla.lslanoe.applicationService.queryService.FileVO;
import com.lsla.lslanoe.applicationService.queryService.FolderNodeVO;
import com.lsla.lslanoe.applicationService.queryService.VersionVO;

import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermission;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.Deque;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;

/* 组件释意 :
    **版本对比的函数类** .
    它只有一个用途 : 把两份 VersionVO 变成一份 VersionDiff .
    原话 : "VersionDiffEngine 是一个函数类对象 , 只提供静态函数调用 , 不提供状态和数据存储" .
    故 : 构造器私有 , 类 final , 全部方法 static , 一个字段也没有 .
*/
/* 影射的数据 :
    无 . 它不持有任何数据 —— 输入是参数 , 输出是返回值 ,
    中间状态只活在一次调用自己的栈上 .
*/
/* 拥有的状态 :
    无 . 连一个 static 字段都没有 ( 唯一的常量是"最多报几个差异下标" ) .
*/
/* 职责和边界 :
    1. **只比对 , 不取数** : 它不认识 Mapper , 不知道 Version 怎么装载 ,
       拿到的就是两份已经装齐的 VO .
    2. **只读 VO , 不碰任何业务对象** : 不调用 File 或 Version 的任何方法 ,
       故本类可以在任何地方随手调用 .
    3. **判定全部在此** : 什么叫"同一个文件" , 什么叫"改名" ,
       什么叫"内容变了" —— 判据都写在本类里 , 不下放给 VO .
    4. **不管文件夹的迁移与属性** : 文件夹只按路径判"有 / 没有" .
    5. 边界 : 不格式化 , 不打印 , 不写库 .

    **它对备份与切分机制不作任何要求** :
    本类是"两份 VO 之间"的纯函数 , 两个输入是既成事实 .
    它**不假定** chunkHashList 是怎么切出来的 , 也**不假定** intnlFileId 是怎么定下来的 ;
    那些是 Version 与 File 在备份时的事 , 本类一概不参与、不评判、不要求改变 .

    **判定口径 ( 本类的全部知识 , 全部只针对入参数据 )** :
    一 , **同一个文件** : 两版 intnlFileId 相同 , 即认定为同一个文件 .
        这是主键 ; 路径只是它的一个属性 ( 路径变了 = 移动或改名 ) .
        **身份不同 , 哪怕路径相同 , 也是两个文件** —— 于是得到"一条删除 + 一条新增" .
    二 , **内容是否相同** : 比两块清单 ( chunkHashList ) 是否逐项一致 .
        清单是内容指纹 : 同一份内容切两次得到同一张清单 , 故清单一致即视为内容一致 .
        **指纹不可用时降级** : 若某一侧清单为空而大小非零 ( 没装内容 ) ,
        改按 ( 大小 , 修改时刻 ) 判断 , 并在 ContentChange.basis 与 notes 里写明 .
    三 , **移动还是改名** : 比新旧路径的两截 ——
        父目录同而文件名变 → 改名 ; 文件名同而父目录变 → 移动 ;
        两截都变 → 归入"改名且移动" , 不硬塞进任何一个 .
    四 , **文件夹 : 只看路径在不在** .
        两版都有的路径不出记录 ; 只在一侧有的 , 分别记"新增"与"删除" .
        **不判目录的迁移** , 也不比目录的属性 .
    五 , 身份缺失 ( null ) 的那些文件 , 才退回按路径配对 , 并写进 notes ——
        宁可少说 , 不可猜错 .
*/
/* 一致性 :
    竞写 : **不存在** . 本类无状态 , 不写任何共享数据 ,
           同一组输入在任何线程上并发调用都得到相同结果 ( 纯函数 ) .
    原子性 : 一次调用要么交出完整的 VersionDiff , 要么抛异常 ,
           不会交出半份结论 .
*/
public final class VersionDiffEngine {

    /* 清单比对时最多报出前几个不同位置的下标 , 免得差异列表过长 . */
    private static final int MAX_REPORTED_CHUNK_INDEXES = 20;

    /* 路径排序一律用它 , 使输出次序与平台无关且稳定 . */
    private static final Comparator<Path> PATH_ORDER = Comparator.comparing(Path::toString);

    private VersionDiffEngine() {
        throw new AssertionError("函数类 , 不得实例化");
    }

    /* 职责实现 :
        **用例八 的核心** : 比对两份版本快照 , 交出全部差别 .
    */
    /* 接口释意 :
        输入前一版 ( before ) 与后一版 ( after ) 的 VersionVO ; 输出一份 VersionDiff .
    */
    /* 接口职责 :
        按三条主键次序做 :
            一 , **按身份配对** ( 有身份的 ) : 同身份即同一个文件 ,
                 再看路径变没变 ( 移动 / 改名 ) 、内容变没变 ;
            二 , **按路径兜底** ( 身份缺失的 ) : 只在这些文件上退回路径配对 ;
            三 , **按路径判文件夹** : 只判有 / 没有 .
        最后算两笔总账 : 条数与字节 ( DiffSummary ) , 块层面的空间账 ( ChunkDelta ) .
        **次序固定** : 先身份后路径 , 否则一次搬家会被先按路径认成"删一个加一个" .
        原话 : "重点在显示文件的变化 , intnlFileId 相同的文件认为是同一个文件" .
    */
    /* 一致性 :
        竞写 : 无 ( 本类无状态 ) .
        原子性 : 纯计算 , 要么全部完成 , 要么抛异常 .
    */
    public static VersionDiff cmpDiff(VersionVO before, VersionVO after) {
        Objects.requireNonNull(before, "before");
        Objects.requireNonNull(after, "after");
        if (!Objects.equals(before.repoId(), after.repoId())) {
            throw new IllegalArgumentException(
                    "两个版本不属于同一个 repo : " + before.repoId() + " 与 " + after.repoId()
                            + " ; 跨仓库的文件身份不可比 , 故拒绝比对");
        }

        Tally tally = new Tally();

        /* 同一版内路径必须唯一 : 否则"这个路径上是哪个文件"无从回答 ,
           配对与呈现都会失真 —— 故宁可当场失败 . */
        requireUniquePaths(before);
        requireUniquePaths(after);

        /* ---- 一 , 按身份配对 ---- */
        Map<Long, List<FileVO>> byIdentityBefore = indexByIdentity(before);
        Map<Long, List<FileVO>> byIdentityAfter = indexByIdentity(after);

        Set<Long> identities = new TreeSet<>();
        identities.addAll(byIdentityBefore.keySet());
        identities.addAll(byIdentityAfter.keySet());

        for (Long identity : identities) {
            List<FileVO> bs = sortedByPath(byIdentityBefore.get(identity));
            List<FileVO> as = sortedByPath(byIdentityAfter.get(identity));
            if (bs.size() > 1 || as.size() > 1) {
                tally.notes.add("内部身份 #" + identity + " 在某一侧被 "
                        + Math.max(bs.size(), as.size()) + " 个路径共用 ( 内容相同所致 ) , "
                        + "配对只是按路径就近 , 不代表哪一对才是真实的那次移动 .");
            }
            pairByIdentity(identity, bs, as, tally);
        }

        /* ---- 二 , 身份缺失的才按路径兜底 ---- */
        List<FileVO> withoutIdentityBefore = filesWithoutIdentity(before);
        List<FileVO> withoutIdentityAfter = filesWithoutIdentity(after);
        if (!withoutIdentityBefore.isEmpty() || !withoutIdentityAfter.isEmpty()) {
            tally.notes.add("有 " + (withoutIdentityBefore.size() + withoutIdentityAfter.size())
                    + " 个文件缺少历史内部身份 , 它们退回按路径配对 ; "
                    + "同一路径换了身份的情况在其中无法判出 .");
            pairByPath(withoutIdentityBefore, withoutIdentityAfter, tally);
        }

        /* ---- 三 , 文件夹 : 只看路径在不在 ---- */
        List<FolderDiff> folders = diffFolders(
                flattenFolders(before.folderStructure()),
                flattenFolders(after.folderStructure()));

        tally.files.sort(Comparator.comparing(FileDiff::path, PATH_ORDER));

        return new VersionDiff(before.repoId(), before, after,
                summarize(tally), chunkDelta(before, after),
                tally.files, folders, tally.notes);
    }

    /* 职责实现 :
        把同一个身份在两侧的文件配成对 , 逐个产出结论 ; 配剩的是删与增 .
    */
    /* 接口职责 :
        **配对次序固定** :
            一 , 先认"路径完全没变"的那一对 —— 那是同一个文件原地演进 , 最没有歧义 ;
            二 , 剩下的按路径排序依次配 —— 配上的就是"移动 / 改名" ;
            三 , 还配不上的 , 前一版侧记删除 , 后一版侧记新增 .
        身份被多个路径共用时 , 第二条只是就近配对 , 已在 notes 里声明 .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static void pairByIdentity(Long identity, List<FileVO> bs, List<FileVO> as,
            Tally tally) {

        List<FileVO> leftBefore = new ArrayList<>();
        List<FileVO> leftAfter = new ArrayList<>(as);

        /* 一 , 路径没变的先配 . */
        for (FileVO b : bs) {
            FileVO samePath = takeByPath(leftAfter, b.relativePath());
            if (samePath != null) {
                FileDiff diff = samePathOrNull(identity, b, samePath, tally.notes);
                if (diff == null) {
                    tally.unchanged++;          /* 全同 : 不出记录 , 只计数 */
                } else {
                    tally.files.add(diff);
                }
            } else {
                leftBefore.add(b);
            }
        }

        /* 二 , 剩下的 : 路径变了 , 配上的都算移动 ( 改名 / 换目录 ) . */
        int paired = Math.min(leftBefore.size(), leftAfter.size());
        for (int i = 0; i < paired; i++) {
            tally.files.add(moved(identity, leftBefore.get(i), leftAfter.get(i), tally.notes));
        }
        for (int i = paired; i < leftBefore.size(); i++) {
            tally.files.add(removed(leftBefore.get(i)));
        }
        for (int i = paired; i < leftAfter.size(); i++) {
            tally.files.add(added(leftAfter.get(i)));
        }
    }

    /* 职责实现 :
        身份缺失时 , 退回按路径配对 —— 只在这些文件上退 .
    */
    /* 接口职责 :
        同路径 → 按内容 / 属性比 ( 与身份无关的那部分结论仍然成立 ) ;
        只在一侧 → 删 / 增 .
        **不把身份缺失的文件与有身份的文件互相配对** :
        那会凭空造出"搬家" .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static void pairByPath(List<FileVO> before, List<FileVO> after, Tally tally) {
        Map<Path, FileVO> afterByPath = new LinkedHashMap<>();
        for (FileVO a : sortedByPath(after)) {
            afterByPath.put(a.relativePath(), a);
        }
        for (FileVO b : sortedByPath(before)) {
            FileVO a = afterByPath.remove(b.relativePath());
            if (a == null) {
                tally.files.add(removed(b));
            } else {
                FileDiff diff = samePathOrNull(null, b, a, tally.notes);
                if (diff == null) {
                    tally.unchanged++;
                } else {
                    tally.files.add(diff);
                }
            }
        }
        for (FileVO a : afterByPath.values()) {
            tally.files.add(added(a));
        }
    }

    /* 职责实现 :
        同一个文件、**路径没变** : 先比内容 , 再比属性 .
    */
    /* 接口职责 :
        一 , 内容不同 → CONTENT_CHANGED ;
        二 , 内容相同而属性不同 → METADATA_CHANGED ;
        三 , 全同 → **返回 null** ( 不出记录 , 由调用方计入 unchanged ) .
        本条与身份无关 : 身份只决定"是不是同一个文件" ,
        一旦认定是同路径的同一个文件 , 剩下的就是内容与属性 .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static FileDiff samePathOrNull(Long identity, FileVO b, FileVO a,
            List<String> notes) {

        ContentChange content = contentChange(b, a, notes);
        List<MetadataChange> metadata = metadataChanges(b, a);

        if (!content.equal()) {
            return new FileDiff(FileDiff.FileOperation.CONTENT_CHANGED, a.relativePath(),
                    null, null, true, identity, b, a, content, metadata,
                    "内容改变 ( 内部身份 #" + idText(identity) + " ) : 新增 "
                            + content.onlyInAfter() + " 块 , 消失 " + content.onlyInBefore()
                            + " 块 , 复用 " + content.sharedChunks() + " 块 ; 大小 "
                            + content.sizeBefore() + " → " + content.sizeAfter() + " 字节");
        }
        if (!metadata.isEmpty()) {
            return new FileDiff(FileDiff.FileOperation.METADATA_CHANGED, a.relativePath(),
                    null, null, false, identity, b, a, content, metadata,
                    "内容未变 ; 仅属性变化 : " + metadataSummary(metadata));
        }
        return null;
    }

    /* 职责实现 :
        同一个文件、**路径变了** : 判是改名还是移动 , 并看内容是否同时变了 .
    */
    /* 接口职责 :
        路径两截各比一次 : 父目录同而文件名变 → 改名 ;
        文件名同而父目录变 → 移动 ; 两截都变 → 改名且移动 .
        内容是否变 , 与原地演进用同一套判据 .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static FileDiff moved(Long identity, FileVO b, FileVO a, List<String> notes) {
        Path from = b.relativePath();
        Path to = a.relativePath();

        FileDiff.MoveKind moveKind;
        if (Objects.equals(from.getFileName(), to.getFileName())) {
            moveKind = FileDiff.MoveKind.RELOCATED;
        } else if (Objects.equals(from.getParent(), to.getParent())) {
            moveKind = FileDiff.MoveKind.RENAMED;
        } else {
            moveKind = FileDiff.MoveKind.RENAMED_AND_RELOCATED;
        }

        ContentChange content = contentChange(b, a, notes);
        String what = switch (moveKind) {
            case RENAMED -> "重命名";
            case RELOCATED -> "路径移动";
            case RENAMED_AND_RELOCATED -> "重命名并移动";
        };
        return new FileDiff(FileDiff.FileOperation.MOVED, to, from, moveKind,
                !content.equal(), identity, b, a, content, metadataChanges(b, a),
                what + " ( 内部身份 #" + idText(identity) + " ) : "
                        + pathText(from) + " → " + pathText(to)
                        + (content.equal() ? " , 内容未变" : " , 且内容同时改变"));
    }

    /* 职责实现 :
        造一条"新增"的记录 .
    */
    /* 接口职责 :
        新增的文件只有后一版那一份数据 ; 身份可能是 null ( 未完成识别 ) .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static FileDiff added(FileVO a) {
        return new FileDiff(FileDiff.FileOperation.ADDED, a.relativePath(), null, null,
                false, a.intnlFileId(), null, a, null, List.of(),
                "新增 : " + a.size() + " 字节 / " + a.chunkHashList().size() + " 块"
                        + (a.intnlFileId() == null ? "" : " , 内部身份 #" + a.intnlFileId()));
    }

    /* 职责实现 :
        造一条"删除消失"的记录 .
    */
    /* 接口职责 :
        删除的文件只有前一版那一份数据 ; 身份可能是 null .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static FileDiff removed(FileVO b) {
        return new FileDiff(FileDiff.FileOperation.REMOVED, b.relativePath(), null, null,
                false, b.intnlFileId(), b, null, null, List.of(),
                "删除消失 : " + b.size() + " 字节 / " + b.chunkHashList().size() + " 块"
                        + (b.intnlFileId() == null ? "" : " , 内部身份 #" + b.intnlFileId()));
    }

    /* 职责实现 :
        比对两个文件的**内容** .
    */
    /* 接口职责 :
        一 , 依据优先用块清单 ( 逐项比对 , 最精确 ) ;
        二 , 清单不可用时**降级**为 大小 + 修改时刻 , 并记进 notes ;
        三 , 无论哪种依据 , 都同时给出集合账与位置账 .
        **不可验证时不得声称"未变"** : 那等于替备份机制假设"空清单就代表空内容" .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static ContentChange contentChange(FileVO b, FileVO a, List<String> notes) {
        List<String> beforeHashes = b.chunkHashList();
        List<String> afterHashes = a.chunkHashList();

        boolean fingerprintsUsable = !(beforeHashes.isEmpty() && b.size() > 0)
                && !(afterHashes.isEmpty() && a.size() > 0);

        boolean equal;
        ContentChange.ContentBasis basis;
        if (fingerprintsUsable) {
            basis = ContentChange.ContentBasis.CHUNK_HASHES;
            equal = beforeHashes.equals(afterHashes);
        } else {
            basis = ContentChange.ContentBasis.SIZE_AND_MTIME;
            equal = b.size() == a.size()
                    && Objects.equals(b.lastModifiedTime(), a.lastModifiedTime());
            notes.add("路径 " + pathText(b.relativePath())
                    + " 有一侧没装 chunk 顺序表 ( 清单为空但大小非零 ) , "
                    + "内容改按 大小 + 修改时刻 判断 —— 精度低于逐块比对 .");
        }

        Set<String> beforeSet = new TreeSet<>(beforeHashes);
        Set<String> afterSet = new TreeSet<>(afterHashes);
        int shared = 0;
        for (String h : beforeSet) {
            if (afterSet.contains(h)) {
                shared++;
            }
        }

        int max = Math.max(beforeHashes.size(), afterHashes.size());
        int changed = 0;
        List<Integer> firstIndexes = new ArrayList<>();
        for (int i = 0; i < max; i++) {
            String x = i < beforeHashes.size() ? beforeHashes.get(i) : null;
            String y = i < afterHashes.size() ? afterHashes.get(i) : null;
            if (!Objects.equals(x, y)) {
                changed++;
                if (firstIndexes.size() < MAX_REPORTED_CHUNK_INDEXES) {
                    firstIndexes.add(i);
                }
            }
        }

        return new ContentChange(equal, basis,
                b.size() != a.size(), b.size(), a.size(),
                beforeHashes.size(), afterHashes.size(),
                shared, beforeSet.size() - shared, afterSet.size() - shared,
                changed, firstIndexes);
    }

    /* 职责实现 :
        比对两个文件的**属性** .
    */
    /* 接口职责 :
        四项 : 修改时刻 , 权限位 , 属主 , 属组 .
        **大小不在此列** : 大小是内容的事 , 见 ContentChange.sizeChanged .
        只报真的变了的项 , 未变的不占位置 .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static List<MetadataChange> metadataChanges(FileVO b, FileVO a) {
        List<MetadataChange> changes = new ArrayList<>();
        if (!Objects.equals(b.lastModifiedTime(), a.lastModifiedTime())) {
            changes.add(new MetadataChange("lastModifiedTime",
                    String.valueOf(b.lastModifiedTime()), String.valueOf(a.lastModifiedTime())));
        }
        if (!permissionsText(b.permissions()).equals(permissionsText(a.permissions()))) {
            changes.add(new MetadataChange("permissions",
                    permissionsText(b.permissions()), permissionsText(a.permissions())));
        }
        if (!Objects.equals(b.owner(), a.owner())) {
            changes.add(new MetadataChange("owner", b.owner(), a.owner()));
        }
        if (!Objects.equals(b.group(), a.group())) {
            changes.add(new MetadataChange("group", b.group(), a.group()));
        }
        return changes;
    }

    /* 职责实现 :
        比对两棵目录树 —— **只判路径在不在** .
    */
    /* 接口职责 :
        先各自摊平成"路径 → 节点" , 再求路径并集 :
        只在前一版 → REMOVED ; 只在后一版 → ADDED ; 两版都有 → **不出记录** .
        **不判迁移** ( 目录没有身份 ) , **不比属性** ( 那不属于本用例呈现的差异 ) .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static List<FolderDiff> diffFolders(Map<Path, FolderNodeVO> beforeFolders,
            Map<Path, FolderNodeVO> afterFolders) {

        List<FolderDiff> out = new ArrayList<>();
        Set<Path> allPaths = new TreeSet<>(PATH_ORDER);
        allPaths.addAll(beforeFolders.keySet());
        allPaths.addAll(afterFolders.keySet());

        for (Path path : allPaths) {
            FolderNodeVO b = beforeFolders.get(path);
            FolderNodeVO a = afterFolders.get(path);
            if (b == null) {
                out.add(new FolderDiff(path, FolderDiff.FolderChangeKind.ADDED, a));
            } else if (a == null) {
                out.add(new FolderDiff(path, FolderDiff.FolderChangeKind.REMOVED, b));
            }
            /* 两版都有 : 不出记录 . */
        }
        return out;
    }

    /* 职责实现 :
        算文件的条数与字节总账 .
    */
    /* 接口职责 :
        条数按 FileDiff.operation 分类累加 , **互不重叠** ;
        搬家即使同时改了内容也只计入 moved .
        字节三栏 : 新增 ( 后一版大小 ) / 可回收 ( 前一版大小 ) / 改写 ( 后一版大小 ) ;
        **搬家不计入三栏** —— 它的内容大多本来就已在库里 , 算进来会虚报新存量 .
        unchanged 是"两版都在且全同"的文件数 , 由配对时累计 .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static DiffSummary summarize(Tally tally) {
        int added = 0, removed = 0, moved = 0, renamed = 0, relocated = 0;
        int contentChanged = 0, metadataChanged = 0;
        long bytesAdded = 0, bytesRemoved = 0, bytesModified = 0;

        for (FileDiff f : tally.files) {
            switch (f.operation()) {
                case ADDED -> {
                    added++;
                    bytesAdded += f.after().size();
                }
                case REMOVED -> {
                    removed++;
                    bytesRemoved += f.before().size();
                }
                case MOVED -> {
                    moved++;
                    if (f.moveKind() == FileDiff.MoveKind.RENAMED) {
                        renamed++;
                    } else if (f.moveKind() == FileDiff.MoveKind.RELOCATED) {
                        relocated++;
                    }
                }
                case CONTENT_CHANGED -> {
                    contentChanged++;
                    bytesModified += f.after().size();
                }
                case METADATA_CHANGED -> metadataChanged++;
                default -> throw new IllegalStateException("未覆盖的操作: " + f.operation());
            }
        }
        return new DiffSummary(added, removed, moved, renamed, relocated,
                contentChanged, metadataChanged, tally.unchanged,
                bytesAdded, bytesRemoved, bytesModified);
    }

    /* 职责实现 :
        算两版在 chunk 层面的账 .
    */
    /* 接口职责 :
        把每一版所有文件的 chunk 哈希汇总去重 , 再求交与差 .
        恒等式 chunksAfter = shared + onlyInAfter 由此自然成立 .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static ChunkDelta chunkDelta(VersionVO before, VersionVO after) {
        Set<String> beforeChunks = allChunks(before);
        Set<String> afterChunks = allChunks(after);

        int shared = 0;
        for (String h : beforeChunks) {
            if (afterChunks.contains(h)) {
                shared++;
            }
        }
        return new ChunkDelta(beforeChunks.size(), afterChunks.size(), shared,
                beforeChunks.size() - shared, afterChunks.size() - shared);
    }

    /* ---- 小工具 : 全部无状态 ---- */

    /* 职责实现 :
        校验同一版内没有两个文件占同一个相对路径 .
    */
    /* 接口职责 :
        **报错而非静默合并** : 路径重复意味着这份快照本身自相矛盾 ,
        继续比对只会给出"看起来像"的结论 .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static void requireUniquePaths(VersionVO vo) {
        Set<Path> seen = new TreeSet<>(PATH_ORDER);
        for (FileVO f : vo.files()) {
            if (!seen.add(f.relativePath())) {
                throw new IllegalStateException("版本 " + vo.versionId()
                        + " 里出现重复路径: " + pathText(f.relativePath()));
            }
        }
    }

    private static Map<Long, List<FileVO>> indexByIdentity(VersionVO vo) {
        Map<Long, List<FileVO>> map = new LinkedHashMap<>();
        for (FileVO f : vo.files()) {
            if (f.intnlFileId() != null) {
                map.computeIfAbsent(f.intnlFileId(), k -> new ArrayList<>()).add(f);
            }
        }
        return map;
    }

    private static List<FileVO> filesWithoutIdentity(VersionVO vo) {
        List<FileVO> out = new ArrayList<>();
        for (FileVO f : vo.files()) {
            if (f.intnlFileId() == null) {
                out.add(f);
            }
        }
        return out;
    }

    private static List<FileVO> sortedByPath(List<FileVO> files) {
        List<FileVO> out = new ArrayList<>(files == null ? List.of() : files);
        out.sort(Comparator.comparing(FileVO::relativePath, PATH_ORDER));
        return out;
    }

    /* 取走 ( 并从列表里移除 ) 路径相同的那一个 ; 没有则 null . */
    private static FileVO takeByPath(List<FileVO> candidates, Path path) {
        for (int i = 0; i < candidates.size(); i++) {
            if (candidates.get(i).relativePath().equals(path)) {
                return candidates.remove(i);
            }
        }
        return null;
    }

    private static Map<Path, FolderNodeVO> flattenFolders(FolderNodeVO root) {
        Map<Path, FolderNodeVO> map = new TreeMap<>(PATH_ORDER);
        if (root == null) {
            return map;
        }
        Deque<FolderNodeVO> stack = new ArrayDeque<>();
        stack.push(root);
        while (!stack.isEmpty()) {
            FolderNodeVO node = stack.pop();
            map.put(node.relativePath(), node);
            node.children().forEach(stack::push);
        }
        return map;
    }

    private static Set<String> allChunks(VersionVO vo) {
        Set<String> all = new TreeSet<>();
        for (FileVO f : vo.files()) {
            all.addAll(f.chunkHashList());
        }
        return all;
    }

    private static String permissionsText(Set<PosixFilePermission> p) {
        return p == null || p.isEmpty() ? "(无)" : new TreeSet<>(p).toString();
    }

    private static String metadataSummary(List<MetadataChange> changes) {
        StringBuilder sb = new StringBuilder();
        for (MetadataChange c : changes) {
            if (sb.length() > 0) {
                sb.append(" ; ");
            }
            sb.append(c.field()).append(" ").append(c.before()).append(" → ").append(c.after());
        }
        return sb.toString();
    }

    private static String idText(Long id) {
        return id == null ? "(未知)" : String.valueOf(id);
    }

    private static String pathText(Path p) {
        String s = p == null ? "" : p.toString();
        return s.isEmpty() ? "(根)" : s;
    }

    /* 组件释意 :
        一次调用自己的工作台 : 收结论 , 收说明 , 数"未变"的条数 .
        **它不是引擎的状态** : 每次 cmpDiff 现造一个 , 调用结束即丢 .
        之所以要有它 , 是因为"未变"不产出记录 —— 而总账又需要这个数 ,
        故只能在一处累计 .
    */
    /* 拥有的状态 :
        files : 已产出的结论 ; notes : 降级与存疑说明 ; unchanged : 未变文件计数 .
    */
    /* 职责和边界 :
        1. 只在 cmpDiff 的一次调用内存在 , 不跨线程 , 不跨调用 .
        2. 边界 : 不含任何判定逻辑 .
    */
    /* 一致性 :
        竞写 : 不存在 —— 它从不离开创建它的那次调用的栈 .
        原子性 : 不涉及 .
    */
    private static final class Tally {
        final List<FileDiff> files = new ArrayList<>();
        final List<String> notes = new ArrayList<>();
        int unchanged;
    }
}
