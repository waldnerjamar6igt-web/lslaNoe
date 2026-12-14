package com.lsla.lslanoe.applicationService.queryService;

import com.lsla.lslanoe.applicationService.queryService.FileVO;
import com.lsla.lslanoe.applicationService.queryService.VersionVO;
import com.lsla.lslanoe.domain.mapper.CommandMapper;
import com.lsla.lslanoe.domain.repository.repo.PathStatus;
import com.lsla.lslanoe.domain.repository.repo.Repo;
import com.lsla.lslanoe.domain.repository.version.Version;
import com.lsla.lslanoe.domain.repository.metainfo.File;
import com.lsla.lslanoe.domain.repository.metainfo.FolderStructure;
import org.junit.jupiter.api.Test;

import java.nio.file.Path;
import java.time.Duration;
import java.time.Instant;
import java.util.ArrayList;
import java.util.HashMap;
import java.util.LinkedHashMap;
import java.util.List;
import java.util.Map;
import java.util.Optional;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertFalse;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    验证 QueryService 的**编排** : 排序 , 分页 , 汇总 , 取舍 , 以及"取不到时怎么办" .
    引擎由本文件的假件充任 —— 这里要测的不是"怎么读库" ,
    而是"拿到数据之后排成什么" .
*/
/* 一致性 :
    单线程 ; 不快照 , 不涉及并发 .
*/
class QueryServiceTest {

    /* 职责实现 :
        验证 listRepos 按 repoId 升序 , 且版本数取自 repo 自己的 id 列表 ( 不装载版本 ) .
    */
    @Test
    void 列仓库按id升序且不装载版本() {
        FakeEngine engine = new FakeEngine();
        engine.repos.add(repo(30L, 3));
        engine.repos.add(repo(10L, 1));
        engine.repos.add(repo(20L, 0));

        List<QueryService.RepoSummary> out = new QueryService(engine).listRepos();

        assertEquals(List.of(10L, 20L, 30L), out.stream().map(QueryService.RepoSummary::repoId).toList());
        assertEquals(List.of(1, 0, 3), out.stream().map(QueryService.RepoSummary::versionCount).toList());
        assertTrue(engine.identityCalls.isEmpty(), "列仓库不该装载任何版本");
    }

    /* 职责实现 :
        验证分页 : 新到旧 , 页大小与总页数正确 , 各页不重叠 .
    */
    @Test
    void 列版本分页且由新到旧() {
        FakeEngine engine = new FakeEngine();
        engine.repos.add(repoWithVersions(1L, 101L, 102L, 103L, 104L, 105L));
        for (long id = 101; id <= 105; id++) {
            engine.identities.put(id, version(id, 1L, Instant.ofEpochSecond(id)));
        }
        QueryService layer = new QueryService(engine);

        QueryService.Page<QueryService.VersionSummary> first = layer.listVersions(1L, 1, 2);
        QueryService.Page<QueryService.VersionSummary> second = layer.listVersions(1L, 2, 2);
        QueryService.Page<QueryService.VersionSummary> third = layer.listVersions(1L, 3, 2);

        assertEquals(List.of(105L, 104L), first.items().stream().map(QueryService.VersionSummary::versionId).toList(),
                "第一页应是最新的两个");
        assertEquals(List.of(103L, 102L), second.items().stream().map(QueryService.VersionSummary::versionId).toList());
        assertEquals(List.of(101L), third.items().stream().map(QueryService.VersionSummary::versionId).toList());
        assertEquals(5, first.total());
        assertEquals(3, first.totalPages());
        assertEquals(0, new QueryService.Page<>(1, 10, 0, List.of()).totalPages(), "空结果算 0 页");
    }

    /* 职责实现 :
        验证分页只装载本页 : 不该为了列一页而把全库版本都取一遍 .
    */
    /* 接口职责 :
        这是本层"显式装载"的兑现之处 —— 列表只付一页的内存 .
    */
    @Test
    void 分页只装载本页版本() {
        FakeEngine engine = new FakeEngine();
        engine.repos.add(repoWithVersions(1L, 101L, 102L, 103L, 104L, 105L));
        for (long id = 101; id <= 105; id++) {
            engine.identities.put(id, version(id, 1L, Instant.ofEpochSecond(id)));
        }

        new QueryService(engine).listVersions(1L, 2, 2);

        assertEquals(List.of(103L, 102L), engine.identityCalls, "只该取第二页那两个");
    }

    /* 职责实现 :
        验证取不到的版本被跳过 , 而不是让整页失败 .
    */
    /* 接口职责 :
        取 id 与取身份之间有版本刚被删 , 那不是错误 :
        若这里抛异常 , 用户会以为整个查询坏了 .
    */
    @Test
    void 取不到的版本如实跳过() {
        FakeEngine engine = new FakeEngine();
        engine.repos.add(repoWithVersions(1L, 101L, 102L));
        engine.identities.put(102L, version(102L, 1L, Instant.EPOCH));
        /* 101 不存在 : 模拟刚被删 */

        QueryService.Page<QueryService.VersionSummary> page = new QueryService(engine).listVersions(1L, 1, 10);

        assertEquals(List.of(102L), page.items().stream().map(QueryService.VersionSummary::versionId).toList());
        assertEquals(2, page.total(), "总数仍按 id 列表算 —— 它确实记着两条");
    }

    /* 职责实现 :
        验证版本详情 : 文件按路径排序 , 目录树递归 , 总字节求和 , 单文件型无目录树 .
    */
    @Test
    void 版本详情排成树与文件表() {
        FakeEngine engine = new FakeEngine();
        FolderStructure root = folder("", List.of(folder("src", List.of(folder("src/a", List.of())))));
        File big = file("b.txt", 300);
        File small = file("a.txt", 100);
        Version v = versionWithMeta(100L, root, List.of(big, small));
        engine.metaInfos.put(100L, v);

        QueryService.VersionDetail detail = new QueryService(engine).getVersion(100L);

        assertEquals(List.of("a.txt", "b.txt"), detail.files().stream().map(QueryService.FileSummary::relativePath).toList());
        assertEquals(400, detail.totalBytes());
        assertEquals("", detail.folderTree().relativePath());
        assertEquals(List.of("src"), detail.folderTree().children().stream().map(QueryService.FolderNodeView::relativePath).toList());
        assertEquals("src/a", detail.folderTree().children().get(0).children().get(0).relativePath());

        engine.metaInfos.put(101L, versionWithMeta(101L, null, List.of(file("", 7))));
        QueryService.VersionDetail single = new QueryService(engine).getVersion(101L);
        assertNull(single.folderTree(), "单文件备份没有目录树");
        assertEquals(7, single.totalBytes());
    }

    /* 职责实现 :
        验证仓库统计 : 逻辑量求和 , 最大单版 , 多版重叠路径 , 以及跳过已删版本 .
    */
    /* 接口职责 :
        这些数字必须能被解释 : 逻辑量不是磁盘实占 ——
        测试只锁定"它们怎么算" , 语义限度写在接口注释里 .
    */
    @Test
    void 仓库统计按逻辑量求和() {
        FakeEngine engine = new FakeEngine();
        engine.repos.add(repoWithVersions(1L, 100L, 101L, 102L));
        engine.metaInfos.put(100L, versionWithMeta(100L, null, List.of(file("x", 100), file("y", 50))));
        engine.metaInfos.put(101L, versionWithMeta(101L, null, List.of(file("x", 100))));
        /* 102 不存在 */

        QueryService.RepoStats stats = new QueryService(engine).getRepoStats(1L);

        assertEquals(2, stats.versionCount(), "102 已被删 , 不计入");
        assertEquals(3, stats.fileCount());
        assertEquals(250, stats.logicalBytes());
        assertEquals(150, stats.largestVersionBytes());
        assertEquals(1, stats.multiVersionPaths(), "只有 x 被两版备份过");
    }

    /* 职责实现 :
        验证不存在的仓库 / 版本会明确报错 , 而不是悄悄给空 .
    */
    @Test
    void 不存在的仓库与版本明确报错() {
        QueryService layer = new QueryService(new FakeEngine());

        assertThrows(IllegalArgumentException.class, () -> layer.getRepo(9L));
        assertThrows(IllegalArgumentException.class, () -> layer.getVersion(9L));
        assertThrows(IllegalArgumentException.class, () -> layer.getRepoStats(9L));
        assertThrows(IllegalArgumentException.class, () -> layer.listVersions(9L, 1, 10));
    }

    /* 职责实现 :
        验证非法分页参数被拦下 .
    */
    @Test
    void 非法分页参数被拦下() {
        QueryService layer = new QueryService(new FakeEngine());

        assertThrows(IllegalArgumentException.class, () -> layer.listVersions(1L, 0, 10));
        assertThrows(IllegalArgumentException.class, () -> layer.listVersions(1L, 1, 0));
    }

    /* 职责实现 :
        验证仓库详情只取两端的身份 , 且自动备份取不到时如实为空 .
    */
    @Test
    void 仓库详情只碰两端版本且自动备份可为空() {
        FakeEngine engine = new FakeEngine();
        engine.repos.add(repoWithVersions(1L, 101L, 102L, 103L));
        engine.identities.put(101L, version(101L, 1L, Instant.ofEpochSecond(100)));
        engine.identities.put(103L, version(103L, 1L, Instant.ofEpochSecond(300)));

        QueryService.RepoDetail detail = new QueryService(engine).getRepo(1L);

        assertEquals(Instant.ofEpochSecond(300), detail.latestVersionTime());
        assertEquals(Instant.ofEpochSecond(100), detail.earliestVersionTime());
        assertEquals(2, engine.identityCalls.size(), "只该取最早与最晚两个");
        assertTrue(engine.identityCalls.containsAll(List.of(101L, 103L)));
        assertNull(detail.autoBackupInterval());
        assertNull(detail.nextAutoBackupTime());
    }

    /* 职责实现 :
        验证取得到自动备份设置时如实透出 .
    */
    @Test
    void 自动备份设置透出() {
        FakeEngine engine = new FakeEngine();
        engine.repos.add(repoWithVersions(1L, 101L));
        engine.identities.put(101L, version(101L, 1L, Instant.EPOCH));
        engine.autoBackup.put(1L, new com.lsla.lslanoe.domain.mapper.QueryMapper.AutoBackupView(1L, Duration.ofMinutes(30),
                Instant.ofEpochSecond(10), Instant.ofEpochSecond(1810)));

        QueryService.RepoDetail detail = new QueryService(engine).getRepo(1L);

        assertEquals(Duration.ofMinutes(30), detail.autoBackupInterval());
        assertEquals(Instant.ofEpochSecond(1810), detail.nextAutoBackupTime());
    }

    /* 职责实现 :
        验证格式化器不写终端 , 只返回行 ; 且统计结果里必须带上"非磁盘实占"的说明 .
    */
    /* 接口职责 :
        把"这是逻辑量"写进给人看的输出里 ——
        否则用户会把它当成磁盘占用 , 那是错误的引导 .
    */
    @Test
    void 格式化只返回行且声明逻辑量() {
        QueryService.RepoStats stats = new QueryService.RepoStats(1L, 2, 3, 250, 150, 1);
        List<String> lines = QueryFormatter.formatRepoStats(stats);

        assertFalse(lines.isEmpty());
        assertTrue(lines.stream().anyMatch(l -> l.contains("逻辑量")), "必须声明不是磁盘实占");
        assertTrue(lines.stream().anyMatch(l -> l.contains("chunk")), "必须说明实占要去 chunk 侧看");

        QueryService.Page<QueryService.VersionSummary> empty = new QueryService.Page<>(1, 10, 0, List.of());
        assertTrue(QueryFormatter.formatVersions(empty).stream().anyMatch(l -> l.contains("没有版本")));
    }

    /* 职责实现 :
        验证引擎交回**档位不够**的版本时 , 本层当场说清楚缺什么 .
    */
    /* 接口职责 :
        若放任它往下走 , Version.getFiles() 会抛"需要 META_INFO 档" ——
        那会把"引擎给错了东西"误报成"这个版本坏了" ,
        调用方会去查数据损坏 , 查到的却是别处一个接线失误 .
    */
    @Test
    void 引擎交回档位不够的版本时当场说清() {
        FakeEngine engine = new FakeEngine();
        engine.repos.add(repoWithVersions(1L, 100L));
        /* 只装到 IDENTITY 档 , 却出现在 metaInfo 的口子上 —— 典型的接线失误 . */
        engine.metaInfos.put(100L, version(100L, 1L, Instant.EPOCH));

        QueryService layer = new QueryService(engine);
        IllegalStateException e = assertThrows(IllegalStateException.class, () -> layer.getVersion(100L));
        assertTrue(e.getMessage().contains("META_INFO"), "必须指出需要哪一档");
        assertTrue(e.getMessage().contains("QueryMapper.getVersionMetaInfo"),
                "必须指出是引擎那一侧给错了");

        assertThrows(IllegalStateException.class, () -> layer.getRepoStats(1L),
                "统计同样不该把错推给下一层");
    }

    /* 职责实现 :
        验证**对比用例的次序**: 先验同仓 , 再各取快照 ( 前 → 后 ) , 最后比对 .
    */
    /* 接口职责 :
        次序错了会有两种后果 :
        先取快照再验同仓 , 跨仓时白付两份全量快照的内存 ;
        取快照的顺序颠倒 , 呈现里"新增/删除"的方向就整个翻过来 .
    */
    @Test
    void 对比先验同仓再按前后次序取快照() throws Exception {
        FakeEngine engine = new FakeEngine();
        engine.versionRepo.put(100L, 1L);
        engine.versionRepo.put(101L, 1L);

        VersionVO before = vo(1L, 100L, "a.txt", "old");
        VersionVO after = vo(1L, 101L, "a.txt", "new");
        engine.snapshots.put(100L, before);
        engine.snapshots.put(101L, after);

        com.lsla.lslanoe.domain.versionDiffEngine.VersionDiff diff =
                new QueryService(engine).cmpVersionDiff(100L, 101L);

        assertEquals(List.of("100:101"), engine.sameRepoChecks, "第一步必须是同仓校验");
        assertEquals(List.of(100L, 101L), engine.snapshotsRequested, "快照必须按 前 → 后 取");
        assertTrue(diff.files().stream().anyMatch(d -> d.operation()
                == com.lsla.lslanoe.domain.versionDiffEngine.FileDiff.FileOperation.CONTENT_CHANGED),
                "内容不同应判成 CONTENT_CHANGED");
    }

    /* 职责实现 :
        验证跨仓时**在取快照之前**就抛出 —— 一份快照也不该取 .
    */
    @Test
    void 跨仓对比在取快照之前就被拦下() {
        FakeEngine engine = new FakeEngine();
        engine.versionRepo.put(100L, 1L);
        engine.versionRepo.put(200L, 2L);

        QueryService layer = new QueryService(engine);

        assertThrows(IllegalArgumentException.class, () -> layer.cmpVersionDiff(100L, 200L));
        assertTrue(engine.snapshotsRequested.isEmpty(), "跨仓时不该付任何快照的内存");
    }

    private static VersionVO vo(Long repoId, Long versionId, String path, String content) {
        return new VersionVO(repoId, versionId, Instant.EPOCH, Path.of("/tmp/repo" + repoId),
                List.of(new FileVO(Path.of(path), content.length(), Instant.EPOCH, Set.of(),
                        "o", "g", List.of(content), 1L, 1L)),
                null);
    }

    /* ------------------------------------------------------------------ */
    /* 假件 */
    /* ------------------------------------------------------------------ */

    /* 只实现 QueryService 用到的那几个读方法 . */
    private static final class FakeEngine implements com.lsla.lslanoe.domain.mapper.QueryMapper {
        final List<Repo> repos = new ArrayList<>();
        final Map<Long, Version> identities = new HashMap<>();
        final Map<Long, Version> metaInfos = new HashMap<>();
        final Map<Long, com.lsla.lslanoe.domain.mapper.QueryMapper.AutoBackupView> autoBackup = new HashMap<>();
        final List<Long> identityCalls = new ArrayList<>();

        @Override
        public List<Repo> listRepos() {
            return repos;
        }

        @Override
        public Optional<Repo> getRepo(Long repoId) {
            return repos.stream().filter(r -> r.getRepoId().equals(repoId)).findFirst();
        }

        @Override
        public List<Long> listVersionIds(Long repoId) {
            return getRepo(repoId).map(r -> List.copyOf(r.getVersionIds())).orElse(List.of());
        }

        @Override
        public Optional<Version> getVersionIdentity(Long versionId) {
            identityCalls.add(versionId);
            return Optional.ofNullable(identities.get(versionId));
        }

        @Override
        public Optional<Version> getVersionMetaInfo(Long versionId) {
            return Optional.ofNullable(metaInfos.get(versionId));
        }

        @Override
        public Optional<com.lsla.lslanoe.domain.mapper.QueryMapper.AutoBackupView> getAutoBackup(Long repoId) {
            return Optional.ofNullable(autoBackup.get(repoId));
        }

        /* 对比前置 : 同仓校验 ( 这里只看 repoId ) . */
        @Override
        public void requireFromSameRepo(Long versionId1, Long versionId2) {
            sameRepoChecks.add(versionId1 + ":" + versionId2);
            Long r1 = repoOf(versionId1);
            Long r2 = repoOf(versionId2);
            if (r1 == null || !r1.equals(r2)) {
                throw new IllegalArgumentException("不同仓 : " + versionId1 + " / " + versionId2);
            }
        }

        /* 对比快照 : 交一份预先备好的 VO . */
        @Override
        public com.lsla.lslanoe.applicationService.queryService.VersionVO getVersionVOForDiff(Long versionId) {
            snapshotsRequested.add(versionId);
            return snapshots.get(versionId);
        }

        final List<String> sameRepoChecks = new ArrayList<>();
        final List<Long> snapshotsRequested = new ArrayList<>();
        final Map<Long, com.lsla.lslanoe.applicationService.queryService.VersionVO> snapshots = new HashMap<>();
        final Map<Long, Long> versionRepo = new HashMap<>();

        private Long repoOf(Long versionId) {
            Long byMap = versionRepo.get(versionId);
            if (byMap != null) {
                return byMap;
            }
            return identities.containsKey(versionId) ? identities.get(versionId).getRepoId() : null;
        }
    }

    private static Repo repo(Long repoId, int versionCount) {
        List<Long> ids = new ArrayList<>();
        for (int i = 0; i < versionCount; i++) {
            ids.add(1000L + i);
        }
        return com.lsla.lslanoe.domain.repository.repo.RepoFactory.newRepo(repoId, Path.of("/tmp/repo" + repoId), Instant.EPOCH, ids,
                PathStatus.REACHABLE);
    }

    private static Repo repoWithVersions(Long repoId, Long... versionIds) {
        return com.lsla.lslanoe.domain.repository.repo.RepoFactory.newRepo(repoId, Path.of("/tmp/repo" + repoId), Instant.EPOCH,
                List.of(versionIds), PathStatus.REACHABLE);
    }

    private static Version version(Long versionId, Long repoId, Instant generateTime) {
        return com.lsla.lslanoe.domain.repository.version.VersionFactory.newVersion(repoId, versionId, generateTime, Path.of("/tmp/repo" + repoId));
    }

    private static Version versionWithMeta(Long versionId, FolderStructure tree, List<File> files) {
        return com.lsla.lslanoe.domain.repository.version.VersionFactory.newVersion(1L, versionId, Instant.EPOCH, Path.of("/tmp/repo1"),
                tree, files, Version.LoadScope.CONTENT);
    }

    private static FolderStructure folder(String relativePath, List<FolderStructure> children) {
        return new FolderStructure(Path.of(relativePath), Instant.EPOCH, Set.of(), "o", "g", children);
    }

    private static File file(String relativePath, long size) {
        return new File(Path.of(relativePath), size, Instant.EPOCH, Set.of(), "o", "g",
                List.of(), 1L, 1L, 1L);
    }
}
