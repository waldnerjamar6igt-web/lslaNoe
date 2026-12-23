// 包释意 :
//    **写那一路的编排** .
//    一 , **CommandService** —— 六个写用例的编排 :
//        generateRepo / backUpRepo / restoreVersionTo / removeVersion（含无头 chunk 清理）/
//        removeRepo / maintainRepoPathStatus .
//        它只认识 CommandMapper、QueryMapper（仅取锁键）、ChunkManager 与门锁端口 ,
//        不写一行 SQL , 不碰一个字节的存储细节 .
//    二 , **门锁机制不在本包** —— 已收口到 applicationService::lock ;
//        只有 CommandService 显式取锁 / 还锁（异常由 lockGuard 兜底），
//        其它组件不直接调用锁 .
//        写用例均在 CommandService 内显式开启/提交/回滚事务 ,
//        Mapper 与 ChunkManager 共享同一 SQLite 事务 .
//
//    CommandService 对 QueryMapper 的唯一用途 :
//        在按 versionId 取锁前 , 经 queryMapper.getRepoIdForVersion 只读解析锁键 ;
//        取锁 / 还锁本身只走 lockManager , 不交给 mapper .

#[path = "commandService.rs"]
mod commandServiceModule;
pub use commandServiceModule::commandService;
