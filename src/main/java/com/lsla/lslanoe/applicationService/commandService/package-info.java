/* 包释意 :
    **写那一路的编排** .
    一 , **CommandService** —— 七个写用例的编排 :
        generateRepo / backUpRepo / restoreVersionTo / removeVersion /
        removeRepo / cleanHeadlessChunk / maintainRepoPathStatus .
        它只认识 **CommandMapper** 与 **ChunkManager** , 不写一行 SQL , 不碰一个字节的存储细节 .
    二 , **LockManager** —— 门锁端口 ; 取锁还锁的**纪律**归 CommandService .
        现状 : 门锁尚未接入 , 七个流程都还不取锁 ; 事务只包在 generateRepo 与 backUpRepo 两处 .

    **它为什么不认识 QueryMapper** :
    它负责"改" , 一个改动不需要同时握着一份只读通道 .
    需要读什么 , 由 CommandMapper 上对应的装载接口给出 ( getRepoForMaintainPath 等 ) ——
    那些接口是**为写而读** : 装得刚好够写 , 不多装一个字段 .
    这与 queryService 的"为看而读"是两件事 , 故各走各的口 .
*/
package com.lsla.lslanoe.applicationService.commandService;
