package com.lsla.lslanoe.Domain.RepoQueryEngine;



/* 组件释意 :
    Repo 信息 搜索 读取 引擎
*/
/* 拥有的数据 :
    每个Repo的持久化数据(包括其Version部分) 的读入 权限 . 不具有任何写权限 .
*/
/* 拥有的状态 :
    无
*/
/* 职责和边界 :
    1. 查询软件当前维护的所有Repo的RepoIds , 在终端打印
    2. 查询指定 的Repo 的详细 数据 , 返回 其 Id , 维护路径 , 状态 .
    3. 列出 指定 的Repo 部分 Version 的 VersionId , 及其备份时间 .

*/
/* 一致性 :
    **本组件只读 , 故它面对的竞写只有"读到稍旧的数据"这一种 ,
    而那对查询而言是可以接受的** .
    一 , **它不持有任何状态** , 也不做任何写入 ;
        故它永远不会把数据写坏 .
    二 , **它读到的可能是一个正在被改变的快照** :
        例如某个版本刚被删除 , 查询仍可能列出它 ;
        或某个 repo 刚被创建 , 查询可能还看不到它 .
        这类陈旧读**不构成错误** , 只需在界面上说明 .
    三 , **它与写入方之间没有互斥关系** :
        写入方 ( Repo / Mapper ) 的锁 , 拦不住读 ;
        故本组件**不应当依赖那些锁来保证自己看到一致的快照** ,
        而应当在呈现时说明"这是一个时刻的视图" .
*/


public class RepoQueryEngine {

    public void listAllRepoIds() {
        /* 职责实现 :
            查询软件当前维护的所有Repo的RepoIds , 在终端打印

        */
        /* 接口释意 :

        */
        /* 接口职责 :

        */
        
        
    }


    public void listSpecificRepoInfo(Long RepoId) {
        /* 职责实现 :
            查询指定 的Repo 的详细 数据 , 返回 其 Id , 维护路径 , 状态 .

        */
        /* 接口释意 :

        */
        /* 接口职责 :

        */


    }

    public void listPartVersionIds(int page , int size) {
        /* 职责实现 :
            列出 指定 的Repo 部分 Version 的 VersionId , 及其备份时间 .
        */
        /* 接口释意 :

        */
        /* 接口职责 :

        */

    }







}
















