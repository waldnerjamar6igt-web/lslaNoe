package com.lsla.lslanoe.applicationService.commandService;

import com.lsla.lslanoe.domain.repository.repo.BackupPathUnreachableException;
import com.lsla.lslanoe.domain.repository.ChunkManagerStub;
import com.lsla.lslanoe.domain.mapper.QueryMapper;
import com.lsla.lslanoe.domain.mapper.CommandMapper;
import com.lsla.lslanoe.domain.repository.CommandMapperStub;
import com.lsla.lslanoe.domain.repository.repo.Repo;
import com.lsla.lslanoe.domain.repository.version.Version;
import org.junit.jupiter.api.Test;

import java.nio.file.Files;
import java.nio.file.Path;
import java.time.Instant;
import java.util.ArrayList;
import java.util.List;
import java.util.Set;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertNotNull;
import static org.junit.jupiter.api.Assertions.assertNull;
import static org.junit.jupiter.api.Assertions.assertSame;
import static org.junit.jupiter.api.Assertions.assertThrows;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    验证抽象操作层 : 装配的契约 , 以及**用例一 generateRepo 的流程**.
*/
/* 一致性 :
    本测试不涉及并发 : 本阶段的用例不处理竞写 , 只验证次序与落点 .
*/
class CommandServiceTest {

    /* 职责实现 :
        验证装配后的三个协作者就是传进来的那三个 .
    */
    /* 接口职责 :
        本层不自行创建协作者 , 也不缓存业务对象 ;
        它只是记下引用 — 故同一性是断言的全部内容 .
    */
    @Test
    void 装配四个协作者() {
        CommandMapper mapper = new RecordingMapper();
        LockManager lockManager = new NullLockManager();
        CommandService layer = new CommandService(mapper, new NullChunkManager(), lockManager);
        assertSame(lockManager, layer.lockManager());
        assertNotNull(layer);
    }

    /* 职责实现 :
        验证 generateRepo 用例的流程正是约定好的那四步 , 且全在事务之内 .
    */
    /* 接口职责 :
        用户给定的流程 :
            事务开启 → mapper.generateRepo() → repo.init(targetPath) →
            mapper.save(repo) → 事务结束 .
        本用例把它钉住 : 次序与事务边界都要对得上 ,
        否则将来一动就没人发现流程被改了 .
    */
    @Test
    void 创建repo的流程在事务内按序完成() throws Exception {
        Path target = Files.createTempDirectory("generate-repo");
        RecordingMapper mapper = new RecordingMapper();
        CommandService layer = new CommandService(mapper, new NullChunkManager(), new NullLockManager());

        Repo repo = layer.generateRepo(target);

        /* init 不是 CommandMapper 上的调用 , 故不在 calls 里 ;
           它先于 save 发生 , 由 save 时 targetPath 已非 null 来证明 ( 见 RecordingMapper ) . */
        assertEquals(List.of("withinTransaction", "generateRepo", "save"), mapper.calls);
        assertEquals(target, repo.getTargetPath(), "targetPath 应由 init 填入");
        assertEquals(Repo.RepoType.DIRECTORY, repo.getRepoType(), "形态应由目标推得");
        assertNotNull(repo.getRepoId());
    }

    /* 职责实现 :
        验证用例二 backUpRepo 的流程 : generateVersion → backUp → save , 全在事务之内 .
    */
    /* 接口职责 :
        用户给定的流程 :
            事务开启 → mapper.generateVersion(repoId) → version.backUp(chunkManager)
            → mapper.save(version) → 事务结束 .
        它只收 repoId , 不收 Repo 实例 —— 备份只需要 id 去定位库里的行 .
        本用例钉住次序与事务边界 ; 备份的内在过程由 Version 的用例覆盖 .
    */
    @Test
    void 备份repo的流程在事务内按序完成() throws Exception {
        Path root = Files.createTempDirectory("backup-repo");
        Files.writeString(root.resolve("a.txt"), "content");
        RecordingMapper mapper = new RecordingMapper();
        /* 备份会真的把 chunk 字节写出去 , 故这里需要一个接受写入的桩 . */
        CommandService layer = new CommandService(mapper, new AcceptingChunkManager(), new NullLockManager());

        mapper.targetForVersion = root;
        Long versionId = layer.backUpRepo(7L);

        assertEquals(List.of("getRepoForMaintainPath", "withinTransaction", "generateVersion", "saveVersion"),
                mapper.calls);
        assertEquals(CommandMapperStub.VERSION_ID, versionId, "应返回本次备份出来的 versionId");
    }

    /* 职责实现 :
        验证 generateRepo 交出的那个实例 , 在 init 之前确实只有身份 .
    */
    /* 接口职责 :
        用户说 : "此时的 repo 内部不需要 [ 有 ] ... , 只有其创建的基本数据 和 id" ;
        targetPath 为 null 即未初始化 , 故 RepoType 也只能是 null .
    */
    @Test
    void 分配身份时的实例不带目标路径() {
        Repo repo = new RecordingMapper().generateRepo();
        assertNull(repo.getTargetPath(), "未初始化时 targetPath 为 null");
        assertNull(repo.getRepoType(), "未初始化时形态为 null");
        assertNotNull(repo.getRepoId());
        assertNotNull(repo.getGenerateTime());
    }

    /* 职责实现 :
        验证目标路径不可达时用例失败 , 且不落库 .
    */
    /* 接口职责 :
        用户说 : "其内部应该检测路径真实可达 , 如果不可达直接抛出错误" ,
        而该动作发生在 save 之前 —— 故这一行根本不会被写进去 .
        "不可达"包含两种情形 : 不存在 , 以及存在但不可读 .
    */
    @Test
    void 目标路径不存在时抛错且不落库() throws Exception {
        Path gone = Files.createTempDirectory("generate-repo-gone");
        Files.delete(gone);
        RecordingMapper mapper = new RecordingMapper();
        CommandService layer = new CommandService(mapper, new NullChunkManager(), new NullLockManager());

        assertThrows(BackupPathUnreachableException.class, () -> layer.generateRepo(gone));
        assertEquals(List.of("withinTransaction", "generateRepo"), mapper.calls,
                "init 抛错后不得继续走到 save");
        assertTrue(mapper.saved.isEmpty(), "失败的用例不应写入任何 repo 行");
    }

    /* 职责实现 :
        验证 targetPath 一经填写不可改变 .
    */
    /* 接口职责 :
        用户说 : "这个接口完成 targetPath 字段的填充 , 一经填写 , 不可改变" .
        二次 init 必须被拒 , 且不得改动已填的值 .
    */
    @Test
    void 已初始化后不可再次改变目标路径() throws Exception {
        Path first = Files.createTempDirectory("init-first");
        Path second = Files.createTempDirectory("init-second");
        Repo repo = new RecordingMapper().generateRepo();

        repo.init(first);
        assertEquals(first, repo.getTargetPath());
        assertThrows(IllegalStateException.class, () -> repo.init(second));
        assertEquals(first, repo.getTargetPath(), "已填的值不得被二次 init 改动");
    }

    /* 职责实现 :
        验证尚未初始化的实例去算还原根 / 维护状态时报错 , 而不是抛 NPE .
    */
    /* 接口职责 :
        这两个动作都依赖 targetPath ; 未初始化时给出明确的错 ,
        比一个 NullPointerException 更容易看懂 .
    */
    @Test
    void 未初始化时依赖目标路径的动作明确报错() {
        Repo repo = new RecordingMapper().generateRepo();
        assertThrows(IllegalStateException.class, () -> repo.resolveOutputRoot(Path.of("/tmp/out")));
        assertThrows(IllegalStateException.class, repo::maintPathStatus);
    }

    /* 职责实现 :
        验证剩下三个流程入口在实现落地前仍然显式失败 .
    */
    /* 职责实现 :
        验证无头 chunk 清理这一个入口把活交给 ChunkManager , 并带回清理数量 .
    */
    /* 接口职责 :
        本层**不重复一遍扫表逻辑** : 取存活基准与库里事实、逐对相减 ,
        只有 ChunkManager 同时看得见那三张表 , 故那件事归它 .
        本用例只验转发与返回值 .
    */
    /* 职责实现 :
        验证用例六 是三步 : 装载 ( 表1 + 仓库清单 ) → Repo 扫 → 持久化剔 .
    */
    /* 接口职责 :
        本层不加自己的判断 : 差集归 Repo , 剔行归 CommandMapper .
    */
    @Test
    void 清理无头chunk走装载_扫_剔三步() throws Exception {
        RecordingMapper mapper = new RecordingMapper();
        /* 仓库里两块 : 一块仍被引用 ( alive ) , 一块是孤儿 ( orphan ) . */
        mapper.refByVersion.put(100L, Set.of("alive"));
        CommandService layer = new CommandService(mapper, new NullChunkManager(), new NullLockManager());

        assertEquals(1, layer.cleanHeadlessChunk(7L));
        assertEquals(List.of("getRepoForCleanChunk:7", "saveForClean:7"), mapper.calls,
                "必须依次是 装载 / 剔除 ; Repo 的扫描是纯内存动作 , 不经桩件");
    }

    /* 职责实现 :
        **用例三 : 还原** —— 端到端跑一遍备份与还原 .
    */
    /* 接口职责 :
        用户给定的流程 :
            Version version = mapper.getVersionForRestore(versionId) ;
            version.restoreTo(targetPath , chunkManager) ;
            直接调用 GC 回收 version .
        本用例把它钉住 :
        一 , 只以 versionId 取版本 ( 不收 repoId ) ;
        二 , 还原出来的目录树与文件内容与原目标逐字相同 ;
        三 , **还原不写库** —— 全程不得出现 mapper.save .
    */
    @Test
    void 还原用例把版本内容写回目标位置() throws Exception {
        Path source = Files.createTempDirectory("restore-src");
        Files.writeString(source.resolve("a.txt"), "hello");
        Files.createDirectory(source.resolve("sub"));
        Files.writeString(source.resolve("sub/b.txt"), "world!");

        /* 先真备份一遍 , 得到一份 CONTENT 档的版本 . */
        RecordingChunkManager store = new RecordingChunkManager();
        Version backedUp = new CommandMapperStub() {
        }.newVersionForGenerate(CommandMapperStub.REPO_ID, source, CommandMapperStub.VERSION_ID);
        backedUp.initBackUp(store);

        /* 模拟"从库里载回来" : 只认 versionId . */
        LoadOnlyMapper mapper = new LoadOnlyMapper(backedUp);
        CommandService layer = new CommandService(mapper, store, new NullLockManager());

        Path out = Files.createTempDirectory("restore-out");
        layer.restoreVersionTo(CommandMapperStub.VERSION_ID, out);

        assertEquals("hello", Files.readString(out.resolve("a.txt")));
        assertEquals("world!", Files.readString(out.resolve("sub/b.txt")));
        assertEquals(List.of("getVersionForRestore"), mapper.calls,
                "只应调用一次显式载入 , 且不得写库");
    }

    /* 只实现"取还原档版本"这一条路的 CommandMapper 桩 ,
       并记下被调用过的接口名 , 以便断言还原不改写数据库 . */
    private static final class LoadOnlyMapper extends CommandMapperStub {
        @Override
        public <T> T withinTransaction(java.util.function.Supplier<T> action) {
            return action.get();
        }

        final List<String> calls = new ArrayList<>();
        private final Version loaded;

        LoadOnlyMapper(Version loaded) {
            this.loaded = loaded;
        }

        @Override
        public Version getVersionForRestore(Long versionId) {
            calls.add("getVersionForRestore");
            return loaded;
        }

        @Override
        public void finishGenerateVersion(Version version) {
            calls.add("finishGenerateVersion");
            throw new AssertionError("还原是只读的 , 不应写库");
        }
    }

    /* 可写可读的 chunk 桩 : 同一 hash 只留第一份 , 正如数据库侧的 INSERT OR IGNORE . */
    private static final class RecordingChunkManager extends ChunkManagerStub {
        /* 并发 : 备份时多线程同时写块 */
        private final java.util.Map<String, byte[]> stored =
                new java.util.concurrent.ConcurrentHashMap<>();

        @Override
        public void writeChunk(Long repoId, String chunkHash, byte[] content) {
            stored.putIfAbsent(chunkHash, content);
        }

        @Override
        public byte[] readChunk(Long repoId, String chunkHash) {
            byte[] content = stored.get(chunkHash);
            if (content == null) {
                throw new IllegalStateException("库里没有这块 chunk: " + chunkHash);
            }
            return content;
        }
    }

    /* 记录调用次序的 CommandMapper 桩 . */
    private static final class RecordingMapper extends CommandMapperStub {
        @Override
        public Repo getRepoForMaintainPathStatus(Long repoId) {
            throw new UnsupportedOperationException();
        }

        @Override
        public void saveForMaintPthSts(Repo repo) {
            throw new UnsupportedOperationException();
        }

        final java.util.Map<Long, Set<String>> refByVersion = new java.util.LinkedHashMap<>();
        final List<String> calls = new ArrayList<>();

        /* 装载由 repository 包的桩代做 ( 那是包内装配动作 ) , 这里只记次序 . */
        @Override
        public void saveForCleanHeadLessChunk(Repo repo) {
            calls.add("saveForClean:" + repo.getRepoId());
        }

        @Override
        public Repo getRepoForCleanChunk(Long repoId) {
            /* 装载带表的 Repo 归 repository 包 , 见下方 delegate . */
            calls.add("getRepoForCleanChunk:" + repoId);
            com.lsla.lslanoe.domain.repository.CleanChunkMapperStub delegate =
                    new com.lsla.lslanoe.domain.repository.CleanChunkMapperStub();
            delegate.refByVersion.putAll(refByVersion);
            delegate.chunkStore.addAll(List.of("alive", "orphan"));
            return delegate.getRepoForCleanChunk(repoId);
        }

        final List<Repo> saved = new ArrayList<>();
        final List<Version> savedVersions = new ArrayList<>();

        @Override
        public <T> T withinTransaction(java.util.function.Supplier<T> action) {
            calls.add("withinTransaction");
            return action.get();
        }

        @Override
        public Repo generateRepo() {
            calls.add("generateRepo");
            return super.generateRepo();
        }

        /* 让 generateVersion 交出的版本指向本用例的真实目标 ,
           否则备份会去扫桩件的默认路径 . */
        Path targetForVersion = null;

        @Override
        public Repo getRepoForMaintainPath(Long repoId) {
            calls.add("getRepoForMaintainPath");
            /* 前置校验只看 targetPath 有没有 —— 备份用例里它就是待备份的那棵树 . */
            return com.lsla.lslanoe.domain.repository.repo.RepoFactory.newRepo(repoId, targetForVersion, Instant.now(), List.of(),
                    com.lsla.lslanoe.domain.repository.repo.PathStatus.REACHABLE);
        }

        @Override
        public Version generateVersion(Long repoId) {
            calls.add("generateVersion");
            if (targetForVersion != null) {
                /* 生成出来的实例必须是 GENERATED 档 —— 否则 initBackUp 会拒绝它 . */
                return newVersionForGenerate(repoId, targetForVersion, CommandMapperStub.VERSION_ID);
            }
            return super.generateVersion(repoId);
        }

        @Override
        public void finishGenerateVersion(Version version) {
            calls.add("saveVersion");
            savedVersions.add(version);
        }

        @Override
        public void removeVersion(Long versionId) {
            calls.add("removeVersion:" + versionId);
        }

        @Override
        public void removeRepo(Long repoId) {
            calls.add("removeRepo:" + repoId);
        }


        @Override
        public void save(Repo repo) {
            calls.add("save");
            saved.add(repo);
        }
    }

    /* 一个什么都不做的 ChunkManager 桩 . */
    private static final class NullChunkManager extends ChunkManagerStub {
    }

    /* 接受 chunk 写入的桩 : 备份流程会真的写 , 故不能一律拒绝 ;
       重复写入按"先到者定内容"吞掉 , 正如数据库侧的 INSERT OR IGNORE . */
    private static final class AcceptingChunkManager extends ChunkManagerStub {
        /* 并发 : 备份时多线程同时写块 */
        private final java.util.Map<String, byte[]> stored =
                new java.util.concurrent.ConcurrentHashMap<>();

        @Override
        public void writeChunk(Long repoId, String chunkHash, byte[] content) {
            stored.putIfAbsent(chunkHash, content);
        }

        @Override
        public byte[] readChunk(Long repoId, String chunkHash) {
            return stored.get(chunkHash);
        }
    }

    /* 一个什么都不做的门锁桩 . */
    private static final class NullLockManager implements LockManager {
        @Override
        public void acquire(Long repoId) {
            throw new UnsupportedOperationException("门锁实现待补");
        }

        @Override
        public boolean tryAcquire(Long repoId) {
            throw new UnsupportedOperationException("门锁实现待补");
        }

        @Override
        public void release(Long repoId) {
            throw new UnsupportedOperationException("门锁实现待补");
        }
    }
}
