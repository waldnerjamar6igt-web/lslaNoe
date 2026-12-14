package com.lsla.lslanoe.applicationService.queryService;

import java.time.ZoneId;
import java.time.format.DateTimeFormatter;
import java.util.ArrayList;
import java.util.List;

/* 组件释意 :
    把查询结果**排成给人看的文字** .
    它是纯静态工具 : 无状态 , 不持有任何东西 , 也不知道终端在哪里 .

    **它为什么与 QueryService 分开** :
    QueryService 的职责是"取什么、怎么排" ,
    本类的职责是"怎么写得让人一眼看懂" ——
    两件事的变化原因不同 ( 换界面 , 换列宽 , 换语言 ) ,
    合在一起就会让"多显示一列"变成"改查询层" .
    原话 : "本组件只做编排 , 不做终端输出" —— 故输出落在这里 .
*/
/* 影射的数据 :
    无 .
*/
/* 拥有的状态 :
    无 ( 全部方法为静态) .
*/
/* 职责和边界 :
    1. **只做格式化** : 输入记录 , 输出字符串行 , 不查任何东西 .
    2. **不写终端** : 它返回行 , 由调用方决定印到哪里 ( 控制台 / 日志 / 测试断言 ) .
       这样同一份格式化逻辑可以在测试里被断言 , 而不必去截获标准输出 .
    3. 边界 : 不排序 , 不汇总 , 不判断 — 顺序由 QueryService 决定 .
*/
/* 一致性 :
    竞写 : 无 . 纯函数 , 不触碰任何共享状态 .
    原子性 : 不涉及 .
*/
public final class QueryFormatter {

    private static final DateTimeFormatter TIME =
            DateTimeFormatter.ofPattern("yyyy-MM-dd HH:mm:ss").withZone(ZoneId.systemDefault());

    private QueryFormatter() {
    }

    /* 职责实现 :
        把仓库摘要列表排成一行一条 .
    */
    /* 一致性 : 竞写无 ; 原子性不适用 . */
    public static List<String> formatRepos(List<QueryService.RepoSummary> repos) {
        List<String> lines = new ArrayList<>(repos.size() + 1);
        lines.add("repoId  版本数  路径状态       形态        备份目标");
        for (QueryService.RepoSummary repo : repos) {
            lines.add(String.format("%-6s  %-6d  %-12s  %-10s  %s",
                    repo.repoId(), repo.versionCount(),
                    repo.pathStatus() == null ? "-" : repo.pathStatus().name(),
                    repo.repoType() == null ? "-" : repo.repoType(),
                    repo.targetPath() == null ? "(未初始化)" : repo.targetPath()));
        }
        if (repos.isEmpty()) {
            lines.add("(还没有任何仓库)");
        }
        return lines;
    }

    /* 职责实现 :
        把一个仓库的详情排成若干行 .
    */
    /* 一致性 : 竞写无 ; 原子性不适用 . */
    public static List<String> formatRepoDetail(QueryService.RepoDetail detail) {
        List<String> lines = new ArrayList<>(formatRepos(List.of(detail.summary())));
        lines.add("版本数      : " + detail.versionCount());
        lines.add("最早备份    : " + time(detail.earliestVersionTime()));
        lines.add("最晚备份    : " + time(detail.latestVersionTime()));
        lines.add("自动备份间隔: " + (detail.autoBackupInterval() == null
                ? "(未设置)" : detail.autoBackupInterval()));
        lines.add("下次自动备份: " + time(detail.nextAutoBackupTime()));
        return lines;
    }

    /* 职责实现 :
        把一页版本摘要排成一行一条 , 末行给出分页信息 .
    */
    /* 一致性 : 竞写无 ; 原子性不适用 . */
    public static List<String> formatVersions(QueryService.Page<QueryService.VersionSummary> page) {
        List<String> lines = new ArrayList<>(page.items().size() + 2);
        lines.add("versionId  备份时刻             备份目标");
        for (QueryService.VersionSummary version : page.items()) {
            lines.add(String.format("%-10s  %-19s  %s",
                    version.versionId(), time(version.generateTime()), version.targetPath()));
        }
        if (page.items().isEmpty()) {
            lines.add("(本页没有版本)");
        }
        lines.add(String.format("第 %d / %d 页 , 共 %d 个版本 , 本页 %d 条",
                page.page(), Math.max(page.totalPages(), 1), page.total(), page.items().size()));
        return lines;
    }

    /* 职责实现 :
        把一个版本的内容详情排成"树 + 文件表" .
    */
    /* 一致性 : 竞写无 ; 原子性不适用 . */
    public static List<String> formatVersionDetail(QueryService.VersionDetail detail) {
        List<String> lines = new ArrayList<>();
        lines.add("版本 " + detail.summary().versionId()
                + "  备份时刻 " + time(detail.summary().generateTime()));
        lines.add("文件夹结构 : " + (detail.folderTree() == null ? "(单文件备份 , 无目录树)" : ""));
        if (detail.folderTree() != null) {
            walk(detail.folderTree(), 1, lines);
        }
        lines.add("文件 (" + detail.files().size() + " 个 , 共 " + detail.totalBytes() + " 字节) :");
        for (QueryService.FileSummary file : detail.files()) {
            lines.add(String.format("  %-12d  %s",
                    file.size(), file.relativePath().isEmpty() ? "(根 , 单文件)" : file.relativePath()));
        }
        return lines;
    }

    /* 职责实现 :
        把仓库统计排成若干行 , 并且**必须把"不是磁盘实占"写在结果里** .
    */
    /* 一致性 : 竞写无 ; 原子性不适用 . */
    public static List<String> formatRepoStats(QueryService.RepoStats stats) {
        List<String> lines = new ArrayList<>();
        lines.add("仓库        : " + stats.repoId());
        lines.add("版本数      : " + stats.versionCount());
        lines.add("文件总条数  : " + stats.fileCount());
        lines.add("逻辑总字节  : " + stats.logicalBytes() + " ( 各版本各自那份相加 )");
        lines.add("最大单版字节: " + stats.largestVersionBytes());
        lines.add("多版重叠路径: " + stats.multiVersionPaths() + " 条 ( 被一个以上版本备份过 )");
        lines.add("注 : 以上是**逻辑量** , 不是磁盘实占 . 实占要看 chunk 去重之后库里存了多少 ,");
        lines.add("     那需要 chunk 侧清单 , 本查询拿不到 .");
        return lines;
    }

    private static void walk(QueryService.FolderNodeView node, int depth, List<String> lines) {
        String indent = "  ".repeat(depth);
        lines.add(indent + name(node) + "/");
        for (QueryService.FolderNodeView child : node.children()) {
            walk(child, depth + 1, lines);
        }
    }

    /* 职责 : 只取相对路径的末段 —— 缩进已经表达了层级 ,
       再写一遍全路径会让树读起来像列表 . */
    private static String name(QueryService.FolderNodeView node) {
        String path = node.relativePath();
        if (path == null || path.isEmpty()) {
            return "(根)";
        }
        int slash = path.lastIndexOf('/');
        return slash < 0 ? path : path.substring(slash + 1);
    }

    private static String time(java.time.Instant instant) {
        return instant == null ? "-" : TIME.format(instant);
    }
}
