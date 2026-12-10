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
















