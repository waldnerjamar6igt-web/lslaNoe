package com.lsla.lslanoe.Domain.RepoManageEngine;

import com.lsla.lslanoe.Domain.Repo.Repo;
import java.nio.file.Path;
import java.util.List;

public class RepoManageEngine {
    /* 组件释意 :
        Repo 管理 引擎 , 负责核心业务组件 Repo 的 生命周期 管理 .
        一切对Repo生命周期的重大操作都必须经过RepoManageEngine进行
    */
    /* 拥有的数据 :
        所有Repo的 内存 实例 .
    */
    /* 拥有的状态 :

    */
    /* 职责和边界 :
        0. 负责在软件启动的时候将Repo从持久化数据 变为 内存实例 . 在软件终止时 卸载和销毁所有Repo的实例 .
        1. 返回所有已经实例化的 指定或全部 Repo 的引用 .
        2. 创建新的 Repo
        3. 将Repo的数据删除 , 将实例的生命周期 结束 .
    */



    public void uploadAllRepo() {
        /* 职责实现 :
            将所有Repo从 持久化数据 实例化到内存中变为 单例对象 .
        */
        /* 接口释意 :

        */
        /* 接口职责 :

        */


    }

    public Repo getRepo(Long RepoId) {
        /* 职责实现 :
            实现RepoManageEngine承诺的 获得指定Repo实例的引用.
        */
        /* 接口释意 :

        */
        /* 接口职责 :

        */
        return null ;
    }

    public List<Repo> getAllRepos() {
        /* 职责实现 :
        实现RepoManageEngine承诺的 获得全部Repo实例的引用.
        */
        /* 接口释意 :

        */
        /* 接口职责 :

        */

        return null ;
    }

    public Long createRepo(Path targetPath) {
        /* 职责实现 : 实现RepoManageEngine的承诺 , 创建新的Repo ,完成其初始化和实例化 .

        */
        /* 接口释意 :

        */
        /* 接口职责 :

        */


        return null ;
    }



    private void unLoadAllRepo() {
        /* 职责实现 : 实现RepoManageEngine的承诺 , 在软件结束时 , 卸载所有Repo的实例 .

        */
        /* 接口释意 :

        */
        /* 接口职责 :

        */



 
    }




}









