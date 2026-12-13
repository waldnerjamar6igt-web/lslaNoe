package com.lsla.lslanoe.Domain.RepoQueryEngine;

/* 组件释意 :
    Repo 信息 搜索 读取 引擎
    **它也是"版本具体信息"的呈现之处** :
    Version 自身不提供面向使用者的纯读查询 ,
    那一路归本组件 .
    原话 : "目前还不需要查看Version的具体信息的纯读操作 ,
            后面如果用户需要的话 就让 QueryEngine去实现即可" .
*/
/* 拥有的数据 :
    每个Repo的持久化数据(包括其Version部分) 的读入 权限 . 不具有任何写权限 .
*/
/* 拥有的状态 :
    无
*/
/* 职责和边界 :
    1. 查询软件当前维护的所有Repo的RepoIds , 在终端打印
    2. 查询指定 Repo 的详细数据 , 返回其 id , 维护路径 , 以及 pathStatus .
    3. 列出 指定 的Repo 部分 Version 的 VersionId , 及其备份时间 .
    4. 边界 : **不改动任何数据** . 它只读 , 只呈现 .
    5. 边界 : **版本的具体信息 , 归本组件呈现** ;
       Version 自身不开放面向使用者的纯读查询 .
       原话 : "后面如果用户需要的话 就让 QueryEngine去实现即可" .
    6. 边界 : **本组件不构造 Repo 与 Version** :
       它只读 Mapper 装配好的实例 ;
       即便要呈现一个版本的详情 , 也是向 Mapper 索取 ,
       而不是自行造一个 Version .
       原话 : "repo和version都必须通过mapper组件来实例化" .
    7. **现状 : 三个查询方法都还没有实现** , 调用即抛"查询实现待补" .
       本组件目前只是契约 , 不产生任何可用结果 .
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

    /* 职责实现 :
        查询软件当前维护的所有Repo的RepoIds , 在终端打印
    */
    /* 接口释意 :
        无输入 .
    */
    /* 接口职责 :
        呈现当前被管理的全部 repo 的 id .
    */
    public void listAllRepoIds() {
        throw new UnsupportedOperationException("查询实现待补");
    }

    /* 职责实现 :
        查询指定 Repo 的详细数据 , 返回其 id , 维护路径 , 以及 pathStatus .
    */
    /* 接口释意 :
        输入 repoId .
    */
    /* 接口职责 :
        呈现该 repo 的身份 , 维护路径 , 与记录的路径可达状态 ( PathStatus ) .
    */
    public void listSpecificRepoInfo(Long RepoId) {
        throw new UnsupportedOperationException("查询实现待补");
    }

    /* 职责实现 :
        列出 指定 的Repo 部分 Version 的 VersionId , 及其备份时间 .
    */
    /* 接口释意 :
        输入 repoId , 以及分页的页号与每页条数 .
    */
    /* 接口职责 :
        呈现该 repo 名下某一页版本的 id 与备份时间 .
    */
    public void listPartVersionIds(int page, int size) {
        throw new UnsupportedOperationException("查询实现待补");
    }
}
