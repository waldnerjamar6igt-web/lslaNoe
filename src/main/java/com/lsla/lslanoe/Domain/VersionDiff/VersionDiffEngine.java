package com.lsla.lslanoe.Domain.VersionDiff;

import com.lsla.lslanoe.Domain.RepoQueryEngine.FileVO;
import com.lsla.lslanoe.Domain.RepoQueryEngine.FolderNodeVO;
import com.lsla.lslanoe.Domain.RepoQueryEngine.VersionVO;

import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermission;
import java.util.ArrayDeque;
import java.util.ArrayList;
import java.util.Comparator;
import java.util.Deque;
import java.util.HashMap;
import java.util.HashSet;
import java.util.LinkedHashMap;
import java.util.LinkedHashSet;
import java.util.List;
import java.util.Map;
import java.util.Objects;
import java.util.Set;
import java.util.TreeMap;
import java.util.TreeSet;

/* 组件释意 :
    **版本对比的函数类** .
    它只有一个用途 : 把两份 VersionVO 变成一份 VersionDiff .
    原话 : "VersionDiffEngine 是一个函数类对象 , 只提供静态函数调用 ,
            不提供状态和数据存储" .
    故 : 构造器私有 , 类 final , 全部方法 static , 一个字段也没有 .
*/
/* 影射的数据 :
    无 . 它不持有任何数据 —— 输入是参数 , 输出是返回值 ,
    中间状态只活在一次调用自己的栈上 .
*/
/* 拥有的状态 :
    无 . 连一个 static 字段都没有 .
*/
/* 职责和边界 :
    1. **只比对 , 不取数** : 它不认识 Mapper , 不知道 Version 怎么装载 ,
       拿到的就是两份已经装齐的 VO .
    2. **只读 VO , 不碰任何业务对象** : 不调用 File 的任何方法 ,
       也不需要 Version 的实例 , 故本类可以在任何地方随手调用 .
    3. **判定全部在此** : 什么叫"内容变了" , 什么叫"换了位置" ,
       什么叫"同一个文件的后来者" —— 判据都写在本类里 , 不下放给 VO .
    4. 边界 : 不格式化 , 不打印 , 不写库 .

    **它对备份与切分机制不作任何要求** :
    本类是"两份 VO 之间"的纯函数 , 两个输入是既成事实 .
    它**不假定** chunkHashList 是怎么切出来的 , 也**不假定** intnlFileId 是怎么定下来的 ;
    那些是 Version 与 File 在备份时的事 , 本类一概不参与、不评判、不要求改变 .
    输入若没带齐 ( 身份为 null , 或块清单为空而大小非零 ) ,
    本类就**降级并写明** , 而不是为了得出结论去假设机制的某种性质 .

    **判定口径 ( 本类的全部知识 , 全部只针对入参数据 )** :
    一 , **内容是否相同** : 比两块清单 ( chunkHashList ) 是否逐项一致 .
        清单是"内容指纹" : 同一份内容切两次得到同一张清单 ( 切分对内容确定 ) ,
        故清单一致即视为内容一致 .
        本类**只说"指纹相同"** , 不说"我读过字节" —— 它手里没有字节 .
        若某一侧清单为空而大小非零 , 说明这份 VO 没装内容 ,
        此时**不可验证** , 按"变化"处理并记进 notes 。
    二 , **是否是同一个文件的后来者** : 比 intnlFileId .
        它是入参提供的一个身份字段 ; 两版的值相同 , 才认作同一个文件的演进 .
    三 , **是否换了位置** : 前一版某路径与后一版另一路径 , intnlFileId 相同 .
        按路径比对永远得不出这条结论 —— 它只会说"删了一个 , 又加了一个" .
    四 , **目录搬家** : 由文件身份**推断** , 见 MovedFolder 的说明 .
    五 , 两侧身份缺失 ( null ) 时 , 身份类判定一律不生效 ,
        并在 notes 里写明 —— 宁可少说 , 不可猜错 .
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
        按四个口径分别比对 , 互不重叠 :
            一 , 路径口径 : 每个路径上的增删改 ;
            二 , 身份口径 : 同一个 intnlFileId 换了位置 ;
            三 , 目录口径 : 目录自身的增删与属性变化 ;
            四 , 推断口径 : 整体目录搬家 .
        再算两笔总账 : 条数与字节 ( DiffSummary ) , 块层面的空间账 ( ChunkDelta ) .
        **次序固定为** : 先按路径配对 , 再用身份把"一删一增"归并成"搬家" ,
        最后才落总账 —— 因为总账的口径取决于前面怎么归类 .
        原话 : "我希望的是这个cmpDiff 函数 能 将 两个 版本的 全部差别直观的展示出来" .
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

        List<String> notes = new ArrayList<>();

        /* ---- 一 , 索引两侧 ---- */
        Map<Path, FileVO> beforeByPath = indexByPath(before);
        Map<Path, FileVO> afterByPath = indexByPath(after);

        boolean identityUsable = hasIdentityOnEveryFile(before) && hasIdentityOnEveryFile(after);
        if (!identityUsable) {
            notes.add("某一侧存在缺少历史内部身份的文件 : "
                    + "搬家判定与\"身份被顶替\"判定在本轮未生效 , 退化为按路径与内容比对 .");
        }

        /* ---- 二 , 路径口径 : 同路径先判 , 各自独有的先挂着 ---- */
        Map<Path, FileDiff> samePathDiffs = new TreeMap<>(PATH_ORDER);
        List<FileVO> onlyBeforeCandidates = new ArrayList<>();
        List<FileVO> onlyAfterCandidates = new ArrayList<>();

        for (Map.Entry<Path, FileVO> e : beforeByPath.entrySet()) {
            FileVO b = e.getValue();
            FileVO a = afterByPath.get(e.getKey());
            if (a == null) {
                onlyBeforeCandidates.add(b);
            } else {
                samePathDiffs.put(e.getKey(), diffSamePath(e.getKey(), b, a, notes));
            }
        }
        for (Map.Entry<Path, FileVO> e : afterByPath.entrySet()) {
            if (!beforeByPath.containsKey(e.getKey())) {
                onlyAfterCandidates.add(e.getValue());
            }
        }

        /* ---- 三 , 身份口径 : 把"一删一增"归并成搬家 ---- */
        List<MovedFile> moves = new ArrayList<>();
        Set<Path> movedFrom = new HashSet<>();
        Set<Path> movedTo = new HashSet<>();

        if (identityUsable) {
            matchMoves(onlyBeforeCandidates, onlyAfterCandidates, moves, movedFrom, movedTo, notes);
        }

        /* ---- 四 , 落成人能读的 FileDiff ---- */
        List<FileDiff> files = new ArrayList<>(samePathDiffs.values());

        for (FileVO b : onlyBeforeCandidates) {
            if (movedFrom.contains(b.relativePath())) {
                continue;   /* 它已经以"搬家"的身份进入 moves 一栏 */
            }
            files.add(new FileDiff(b.relativePath(), FileDiff.ChangeKind.REMOVED,
                    b.intnlFileId(), b, null, null, List.of(),
                    "删除 : 内部身份 #" + idText(b.intnlFileId()) + " , 原有 " + b.size() + " 字节 / "
                            + b.chunkHashList().size() + " 块 , 这些块若无其他版本引用即可回收"));
        }
        for (FileVO a : onlyAfterCandidates) {
            if (movedTo.contains(a.relativePath())) {
                continue;   /* 同上 */
            }
            files.add(new FileDiff(a.relativePath(), FileDiff.ChangeKind.ADDED,
                    a.intnlFileId(), null, a, null, List.of(),
                    "新增 : 内部身份 #" + idText(a.intnlFileId()) + " , " + a.size() + " 字节 / "
                            + a.chunkHashList().size() + " 块"));
        }

        /* 搬家**不进 files 一栏** : 它一次涉及两个路径 ,
           而 files 的每条记录只指一个路径 . 见 moves . */

        files.sort(Comparator.comparing(FileDiff::relativePath, PATH_ORDER));

        /* ---- 五 , 目录口径 ---- */
        Map<Path, FolderNodeVO> beforeFolders = flattenFolders(before.folderStructure());
        Map<Path, FolderNodeVO> afterFolders = flattenFolders(after.folderStructure());
        List<FolderDiff> folders = diffFolders(beforeFolders, afterFolders);

        /* ---- 六 , 推断口径 : 整体目录搬家 ---- */
        List<MovedFolder> movedFolders = inferFolderMoves(
                before, after, beforeFolders, afterFolders, notes);

        /* ---- 七 , 两笔总账 ---- */
        DiffSummary summary = summarize(files, moves);
        ChunkDelta chunkDelta = chunkDelta(before, after);

        return new VersionDiff(before.repoId(), before, after, summary, chunkDelta,
                files, moves, folders, movedFolders, notes);
    }

    /* 职责实现 :
        比对两版中**同一路径**上的两个文件 .
    */
    /* 接口职责 :
        判据次序固定 , 先身份 , 再内容 , 最后属性 :
        一 , 身份不同 → REPLACED_IDENTITY ( 内容变没变另见 content 字段 ) ;
        二 , 身份相同 ( 或双方都无身份 ) 且内容不同 → CONTENT_CHANGED ;
        三 , 内容相同但属性不同 → METADATA_CHANGED ;
        四 , 全同 → UNCHANGED .
        **身份优先于内容** : 一个文件被"删掉再放一个同内容的进去" ,
        内容一模一样 , 但它已经不是原来那个文件了 —— 只有身份能说出这件事 .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无中间态 .
    */
    private static FileDiff diffSamePath(Path path, FileVO b, FileVO a, List<String> notes) {
        ContentChange content = contentChange(b, a, notes);
        List<MetadataChange> metadata = metadataChanges(b, a);
        boolean sameIdentity = identitySame(b, a);

        if (!sameIdentity) {
            return new FileDiff(path, FileDiff.ChangeKind.REPLACED_IDENTITY, a.intnlFileId(),
                    b, a, content, metadata,
                    "路径未变 , 但内部身份由 #" + idText(b.intnlFileId()) + " 变为 #"
                            + idText(a.intnlFileId()) + " —— 站在此路径上的已是另一个文件 ; 内容"
                            + (content.equal() ? "完全相同 ( 很可能是复制过来的 )" : "也不同"));
        }
        if (!content.equal()) {
            return new FileDiff(path, FileDiff.ChangeKind.CONTENT_CHANGED, a.intnlFileId(),
                    b, a, content, metadata,
                    "同一内部身份 #" + idText(a.intnlFileId()) + " 的内容演进 : 新增 "
                            + content.onlyInAfter() + " 块 , 消失 " + content.onlyInBefore()
                            + " 块 , 复用 " + content.sharedChunks() + " 块 ; 大小 "
                            + content.sizeBefore() + " → " + content.sizeAfter() + " 字节");
        }
        if (!metadata.isEmpty()) {
            return new FileDiff(path, FileDiff.ChangeKind.METADATA_CHANGED, a.intnlFileId(),
                    b, a, content, metadata,
                    "内容逐字节未变 ; 仅属性变化 : " + metadataSummary(metadata));
        }
        return new FileDiff(path, FileDiff.ChangeKind.UNCHANGED, a.intnlFileId(),
                b, a, content, List.of(), "完全未变");
    }

    /* 职责实现 :
        用历史身份把"只在前一版"与"只在后一版"的路径配对成搬家 .
    */
    /* 接口职责 :
        对每个仍挂着的前一版文件 , 在"只在后一版"的那一堆里找同一个 intnlFileId ;
        找到即记一条 MovedFile , 双方各自从待定列表里划掉 .
        **同一个身份被多个路径复用时** ( 硬链接式的内容重复 ) :
        按路径排序后就近配对 , 并在 notes 里写明"只是就近配对" ,
        不假装知道哪一对才是"真正的那一次搬家" .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 , 只动本次调用自己的局部集合 .
        原子性 : 配对要么成对完成 , 要么两边都不动 .
    */
    private static void matchMoves(List<FileVO> onlyBefore, List<FileVO> onlyAfter,
            List<MovedFile> moves, Set<Path> movedFrom, Set<Path> movedTo, List<String> notes) {

        Map<Long, Deque<FileVO>> afterByIdentity = new HashMap<>();
        onlyAfter.stream()
                .filter(f -> f.intnlFileId() != null)
                .sorted(Comparator.comparing(FileVO::relativePath, PATH_ORDER))
                .forEach(f -> afterByIdentity
                        .computeIfAbsent(f.intnlFileId(), k -> new ArrayDeque<>())
                        .addLast(f));

        Map<Long, Integer> reusedIdentities = new LinkedHashMap<>();

        for (FileVO b : onlyBefore.stream()
                .sorted(Comparator.comparing(FileVO::relativePath, PATH_ORDER)).toList()) {
            if (b.intnlFileId() == null) {
                continue;
            }
            Deque<FileVO> candidates = afterByIdentity.get(b.intnlFileId());
            if (candidates == null || candidates.isEmpty()) {
                continue;
            }
            FileVO a = candidates.pollFirst();
            moves.add(new MovedFile(b.relativePath(), a.relativePath(), b.intnlFileId(),
                    !b.chunkHashList().equals(a.chunkHashList()), b, a));
            movedFrom.add(b.relativePath());
            movedTo.add(a.relativePath());
            reusedIdentities.merge(b.intnlFileId(), 1, Integer::sum);
        }

        reusedIdentities.forEach((id, count) -> {
            if (count > 1) {
                notes.add("内部身份 #" + id + " 在两侧各出现多份 , 搬家只是按路径就近配对 , "
                        + "不代表哪一对才是真实的那次移动 .");
            }
        });
    }

    /* 职责实现 :
        比对两个文件的**内容** , 以 chunk 顺序表为准 .
    */
    /* 接口职责 :
        一 , equal : 两张表逐项相同 , **且这条比对本轮真的可验证**
           ( 某一侧清单为空而大小非零时 , 视为不可验证 , equal 取 false ) ;
        二 , 集合账 : sharedChunks / onlyInBefore / onlyInAfter ( 按哈希去重 ) ;
        三 , 位置账 : 按下标逐位比对 , 得出改动位置与个数 ( 只报前若干个 ) .
        **集合账与位置账都要** :
        集合账回答"多存/可回收多少块" , 位置账回答"改在文件的哪一段" ;
        局部改写时前者大后者小 , 整块重排时两者都大 .
        **不可验证时不得声称"未变"** : 那等于替备份机制假设"空清单就代表空内容" .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无中间态 .
    */
    private static ContentChange contentChange(FileVO b, FileVO a, List<String> notes) {
        List<String> beforeHashes = b.chunkHashList();
        List<String> afterHashes = a.chunkHashList();

        boolean comparable = !(beforeHashes.isEmpty() && b.size() > 0)
                && !(afterHashes.isEmpty() && a.size() > 0);
        boolean equal = comparable && beforeHashes.equals(afterHashes);
        if (!comparable) {
            notes.add("路径 " + pathText(b.relativePath())
                    + " 有一侧没装 chunk 顺序表 ( 清单为空但大小非零 ) , "
                    + "内容是否相同**无法验证** , 已按变化处理 .");
        }

        Set<String> beforeSet = new LinkedHashSet<>(beforeHashes);
        Set<String> afterSet = new LinkedHashSet<>(afterHashes);

        int shared = 0;
        for (String h : beforeSet) {
            if (afterSet.contains(h)) {
                shared++;
            }
        }
        int onlyInBefore = beforeSet.size() - shared;
        int onlyInAfter = afterSet.size() - shared;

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

        return new ContentChange(equal,
                b.size() != a.size(), b.size(), a.size(),
                beforeHashes.size(), afterHashes.size(),
                shared, onlyInBefore, onlyInAfter, changed, firstIndexes);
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
        if (!permissions(b.permissions()).equals(permissions(a.permissions()))) {
            changes.add(new MetadataChange("permissions",
                    permissions(b.permissions()), permissions(a.permissions())));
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
        把两棵树摊平成"路径 → 节点" , 再按路径比对 .
    */
    /* 接口职责 :
        摊平是为了让比对只看一层 , 不必递归比较两棵树 ;
        目录没有身份 , 故这里唯一的判据就是路径 .
        根的路径是空路径 , 两侧都有 , 且通常属性未变 , 故它一般不产生噪声 .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static List<FolderDiff> diffFolders(Map<Path, FolderNodeVO> beforeFolders,
            Map<Path, FolderNodeVO> afterFolders) {

        List<FolderDiff> out = new ArrayList<>();
        Map<Path, FolderNodeVO> all = new TreeMap<>(PATH_ORDER);
        all.putAll(beforeFolders);
        all.putAll(afterFolders);

        for (Map.Entry<Path, FolderNodeVO> e : all.entrySet()) {
            Path path = e.getKey();
            FolderNodeVO b = beforeFolders.get(path);
            FolderNodeVO a = afterFolders.get(path);
            if (b == null) {
                out.add(new FolderDiff(path, FolderDiff.FolderChangeKind.ADDED, null, a, List.of()));
            } else if (a == null) {
                out.add(new FolderDiff(path, FolderDiff.FolderChangeKind.REMOVED, b, null, List.of()));
            } else {
                List<MetadataChange> changes = folderMetadataChanges(b, a);
                out.add(new FolderDiff(path,
                        changes.isEmpty() ? FolderDiff.FolderChangeKind.UNCHANGED
                                : FolderDiff.FolderChangeKind.METADATA_CHANGED,
                        b, a, changes));
            }
        }
        return out;
    }

    /* 职责实现 :
        由文件身份推断"整棵目录搬了家" .
    */
    /* 接口职责 :
        对每个"只在前一版"的目录 R 与每个"只在后一版"的目录 N ,
        取各自子树下的文件身份集合 ; **两边都不为空且完全相等**时 , 判定 R 搬到 N .
        只用文件身份 , 因为目录本身没身份 .
        **这是推断 , 故写进 notes 与本记录自己的栏位** ,
        并明确它与逐个 MovedFile 并存 , 不吞掉更细的结论 .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static List<MovedFolder> inferFolderMoves(VersionVO before, VersionVO after,
            Map<Path, FolderNodeVO> beforeFolders, Map<Path, FolderNodeVO> afterFolders,
            List<String> notes) {
        /* beforeFolders / afterFolders 只用来分辨"哪些目录是新增的、哪些消失了" . */

        List<Path> removedFolders = beforeFolders.keySet().stream()
                .filter(p -> !afterFolders.containsKey(p)).sorted(PATH_ORDER).toList();
        List<Path> addedFolders = afterFolders.keySet().stream()
                .filter(p -> !beforeFolders.containsKey(p)).sorted(PATH_ORDER).toList();

        if (removedFolders.isEmpty() || addedFolders.isEmpty()) {
            return List.of();
        }

        /* 身份信息不全时不做推断 : 少说 , 不可猜错 . */
        if (!hasIdentityOnEveryFile(before) || !hasIdentityOnEveryFile(after)) {
            notes.add("目录搬家推断未生效 : 有一侧缺少文件历史身份 .");
            return List.of();
        }

        List<MovedFolder> moves = new ArrayList<>();
        Set<Path> consumedAdded = new HashSet<>();

        for (Path from : removedFolders) {
            Set<Long> fromIds = identitySetUnderFiles(before, from);
            if (fromIds.isEmpty()) {
                continue;
            }
            for (Path to : addedFolders) {
                if (consumedAdded.contains(to)) {
                    continue;
                }
                Set<Long> toIds = identitySetUnderFiles(after, to);
                if (toIds.isEmpty() || !toIds.equals(fromIds)) {
                    continue;
                }
                consumedAdded.add(to);
                moves.add(new MovedFolder(from, to, fromIds.size(),
                        fromIds.stream().sorted().toList()));
                break;
            }
        }

        if (!moves.isEmpty()) {
            notes.add("目录搬家是按\"子树内文件身份集合完全相等\"推断的 , 属推断而非事实 ; "
                    + "若两个目录本就装着一模一样的一组文件 , 也可能被误判成搬家 .");
        }
        return moves;
    }

    /* 职责实现 :
        算两笔总账 .
    */
    /* 接口职责 :
        条数按 FileDiff.kind 分类累加 , **搬家单列** , 不重复计入增删 ;
        字节按三个口径累加 ( 见 DiffSummary 的说明 ) .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 .
        原子性 : 无 .
    */
    private static DiffSummary summarize(List<FileDiff> files, List<MovedFile> moves) {
        int added = 0, removed = 0, contentChanged = 0, metadataChanged = 0, unchanged = 0, replaced = 0;
        long bytesAdded = 0, bytesRemoved = 0, bytesModified = 0;

        for (FileDiff f : files) {
            switch (f.kind()) {
                case ADDED -> {
                    added++;
                    bytesAdded += f.after().size();
                }
                case REMOVED -> {
                    removed++;
                    bytesRemoved += f.before().size();
                }
                case CONTENT_CHANGED -> {
                    contentChanged++;
                    bytesModified += f.after().size();
                }
                case METADATA_CHANGED -> metadataChanged++;
                case UNCHANGED -> unchanged++;
                case REPLACED_IDENTITY -> {
                    /* 路径被另一个文件占据 : 后者的内容要新存 ,
                       前者的内容随之失去这最后一个引用 , 故两边都要记 . */
                    replaced++;
                    bytesAdded += f.after().size();
                    bytesRemoved += f.before().size();
                }
                default -> throw new IllegalStateException("未覆盖的变化种类: " + f.kind());
            }
        }
        return new DiffSummary(added, removed, contentChanged, metadataChanged, unchanged,
                moves.size(), replaced, bytesAdded, bytesRemoved, bytesModified);
    }

    /* 职责实现 :
        算两版在 chunk 层面的账 .
    */
    /* 接口职责 :
        把每一版所有文件的 chunk 哈希汇总去重 , 再求交与差 .
        恒等式 chunksAfter = shared + onlyInAfter 由此自然成立 .
    */
    /* 一致性 :
        竞写 : 无 . 纯函数 。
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

    private static final Comparator<Path> PATH_ORDER = Comparator.comparing(Path::toString);

    private static Map<Path, FileVO> indexByPath(VersionVO vo) {
        Map<Path, FileVO> map = new LinkedHashMap<>();
        for (FileVO f : vo.files()) {
            FileVO previous = map.put(f.relativePath(), f);
            if (previous != null) {
                throw new IllegalStateException("版本 " + vo.versionId() + " 里出现重复路径: "
                        + pathText(f.relativePath()));
            }
        }
        return map;
    }

    private static boolean hasIdentityOnEveryFile(VersionVO vo) {
        return vo.files().stream().allMatch(f -> f.intnlFileId() != null);
    }

    private static boolean identitySame(FileVO b, FileVO a) {
        if (b.intnlFileId() == null || a.intnlFileId() == null) {
            return true;   /* 身份缺失时不主张"换了个文件" , 免得凭空造出差异 */
        }
        return Objects.equals(b.intnlFileId(), a.intnlFileId());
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

    private static List<MetadataChange> folderMetadataChanges(FolderNodeVO b, FolderNodeVO a) {
        List<MetadataChange> changes = new ArrayList<>();
        if (!Objects.equals(b.lastModifiedTime(), a.lastModifiedTime())) {
            changes.add(new MetadataChange("lastModifiedTime",
                    String.valueOf(b.lastModifiedTime()), String.valueOf(a.lastModifiedTime())));
        }
        if (!permissions(b.permissions()).equals(permissions(a.permissions()))) {
            changes.add(new MetadataChange("permissions",
                    permissions(b.permissions()), permissions(a.permissions())));
        }
        if (!Objects.equals(b.owner(), a.owner())) {
            changes.add(new MetadataChange("owner", b.owner(), a.owner()));
        }
        if (!Objects.equals(b.group(), a.group())) {
            changes.add(new MetadataChange("group", b.group(), a.group()));
        }
        return changes;
    }

    /* 某目录子树下 ( 含该目录自身 ) 的全部文件身份 . */
    private static Set<Long> identitySetUnderFiles(VersionVO vo, Path folder) {
        Set<Long> ids = new TreeSet<>();
        for (FileVO f : vo.files()) {
            if (f.intnlFileId() == null) {
                continue;
            }
            /* 空路径即根 : 根之下的一切 , 故不必再判 startsWith . */
            if (folder.toString().isEmpty() || f.relativePath().startsWith(folder)) {
                ids.add(f.intnlFileId());
            }
        }
        return ids;
    }

    private static Set<String> allChunks(VersionVO vo) {
        Set<String> all = new HashSet<>();
        for (FileVO f : vo.files()) {
            all.addAll(f.chunkHashList());
        }
        return all;
    }

    private static String permissions(Set<PosixFilePermission> p) {
        if (p == null || p.isEmpty()) {
            return "(无)";
        }
        return new TreeSet<>(p).toString();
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
}
