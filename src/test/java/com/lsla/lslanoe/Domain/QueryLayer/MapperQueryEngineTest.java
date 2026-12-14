package com.lsla.lslanoe.Domain.QueryLayer;

import com.lsla.lslanoe.Domain.repository.Mapper;
import com.lsla.lslanoe.Domain.repository.MapperStub;
import com.lsla.lslanoe.Domain.repository.PathStatus;
import com.lsla.lslanoe.Domain.repository.Repo;
import com.lsla.lslanoe.Domain.repository.Version;
import org.junit.jupiter.api.Test;

import java.nio.file.Path;
import java.time.Duration;
import java.time.Instant;
import java.util.List;
import java.util.Optional;

import static org.junit.jupiter.api.Assertions.assertEquals;
import static org.junit.jupiter.api.Assertions.assertTrue;

/* 组件释意 :
    验证 MapperQueryEngine 的**转发是否忠实** :
    它不加判断 , 不吞异常 , 不给默认值 .
    这是过渡件的全部职责 —— 它顶替的 RepoQueryEngine 一定位 , 本类就该被删掉 .
*/
/* 一致性 :
    单线程 ; 只读 .
*/
class MapperQueryEngineTest {

    /* 职责实现 :
        验证按 id 取 repo 是从全量结果里筛 , 且取不到时为空 .
    */
    @Test
    void 按id取repo且取不到为空() {
        MapperQueryEngine engine = new MapperQueryEngine(new LoadReposMapper());

        assertEquals(Optional.of(2L), engine.getRepo(2L).map(Repo::getRepoId));
        assertTrue(engine.getRepo(9L).isEmpty());
    }

    /* 职责实现 :
        验证版本两档原样转发 ; Mapper 返回 null 时转成空 , 而不是伪造一个空壳 .
    */
    @Test
    void 版本两档忠实转发() {
        MapperQueryEngine engine = new MapperQueryEngine(new LoadReposMapper());

        assertEquals(Optional.of(100L), engine.getVersionIdentity(100L)
                .map(Version::getVersionId));
        assertTrue(engine.getVersionIdentity(999L).isEmpty(), "null 应转成空");
        assertTrue(engine.getVersionMetaInfo(999L).isEmpty());
    }

    /* 职责实现 :
        验证自动备份设置没有记录时为空 —— 不编造默认间隔 .
    */
    /* 接口职责 :
        查询层若把"未设置"说成"30 分钟" , 用户会据此等一个永不发生的备份 .
    */
    @Test
    void 自动备份取不到时不编造默认值() {
        MapperQueryEngine engine = new MapperQueryEngine(new LoadReposMapper());

        assertTrue(engine.getAutoBackup(1L).isEmpty());
    }

    /* 职责实现 :
        验证有记录时逐字段透出 .
    */
    @Test
    void 自动备份逐字段透出() {
        LoadReposMapper mapper = new LoadReposMapper();
        mapper.autoBackup = new Mapper.AutoBackupState(1L, Duration.ofHours(2),
                Instant.ofEpochSecond(5), Instant.ofEpochSecond(7205));
        MapperQueryEngine engine = new MapperQueryEngine(mapper);

        QueryEngine.AutoBackupView view = engine.getAutoBackup(1L).orElseThrow();
        assertEquals(Duration.ofHours(2), view.interval());
        assertEquals(Instant.ofEpochSecond(5), view.lastBackupTime());
        assertEquals(Instant.ofEpochSecond(7205), view.nextBackupTime());
    }

    /* 只覆写本测试要用的读方法 . */
    private static final class LoadReposMapper extends MapperStub {
        Mapper.AutoBackupState autoBackup;

        @Override
        public List<Repo> loadRepos() {
            return List.of(
                    Mapper.newRepo(1L, Path.of("/tmp/a"), Instant.EPOCH, List.of(), PathStatus.REACHABLE),
                    Mapper.newRepo(2L, Path.of("/tmp/b"), Instant.EPOCH, List.of(), PathStatus.UNREACHABLE));
        }

        @Override
        public Version getVersionIdentity(Long versionId) {
            return versionId == 100L ? Mapper.newVersion(1L, 100L, Instant.EPOCH, Path.of("/tmp/a")) : null;
        }

        @Override
        public Version getVersionMetaInfo(Long versionId) {
            return versionId == 100L ? Mapper.newVersion(1L, 100L, Instant.EPOCH, Path.of("/tmp/a")) : null;
        }

        @Override
        public Mapper.AutoBackupState loadAutoBackupState(Long repoId) {
            return autoBackup;
        }
    }
}
