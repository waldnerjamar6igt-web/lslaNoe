package com.lsla.lslanoe.Domain.Repo;

import com.lsla.lslanoe.Domain.Repo.Enum.RepoStatusChange;
import java.nio.file.Path;

/* 组件释意
    这是一个较重的业务对象 , 是单例对象 , 每个 Repo 都是该自动备份软件备份目标仓库的 投影 .
    需要在内存中持续存在 , 直到 整个软件 在 用户要求 下 对 其影射的 目标目录 彻底停止维护(删除) , Repo才进行销毁 .
*/
/* 持有的数据 :
    要备份的目标仓库的路径 .
    懒持有 Version 备份产生的历史 Version
    (因为性能考虑 , 故将Version拆分为Repo的子组件 , 在语言和思维逻辑上Version依然为Repo的一部分 ,
    但是在代码上做了拆分(lazyLoad), Version在内存中的实例会占用大量的内存 , 故此分离 , 只有在需要的时候才将其实例化
    对其进行操作 , 操作结束后一定要调用卸载函数对其进行持久化卸载和销毁) . 
    在文件系统中其对应的chunk仓库的所有者

*/
/* 拥有的状态 :
    isAbnormal : 如果为 true , 则表明 Repo的要备份的目标路径失效了 (无法找到或者无法访问) , 如果为 false 则表明目标路径可以访问 , 可以正常备份 .

*/
/* 职责和边界 :
    对于目标路径进行备份操作 , 并且维护产生的历史Version .

    实现Version的lazyLoad , 在需要的情况下 从 持久化数据中 懒加在指定或者全部Version 到自身 .
    调用Version的还原职责 , 可以将Version 整体(包括其文件结构 , 文件 , 文件的metaData) 还原到指定路径下 .
    调用Version的维护备份产生的历史职责 , 提供对其的清理删除 操作 .
        在删除Version后, 进行维护chunk , 对于当前repo管理的chunk仓库做 去重处理 . 

    彻底将自身影射的Repo停止维护(删除Version数据和chunk仓库等 , 销毁自身) .
    维护自身路径可达是否发生异常 , 并且提供检查后恢复异常的措施 .



*/

public class Repo {
    boolean isAbnormal ;


    public void backUp(Version version) {
        /* 前置合法性 :
            当Repo处于 isAbnormal状态下 , 不可以进行此操作 

        */

        /* 职责实现 :
            实现Repo组件承诺的备份操作 .
        */
        /* 接口释意 :
            由于Repo 和 Version 分离 , Version实际上持有 部分 历史文件的数据 . 所以备份操作需要对Version进行写 .
        */
        /* 接口职责 :
            利用Version扫描目标路径的整体(文件结构 和 文件metaData)并且记录入Version .
            在该接口内部实现 将 chunker的切分去重入Repo管理的chunk仓库 , 产生chunkOrderList ，并且写入Version .
        */


    }



    public RepoStatusChange maintainSelfStatus(){
        /* 职责实现 :
            实现Repo组件承诺的维护自身状态 .
        */
        /* 接口释意 :
            1. 检查repo所影射的备份目标路径是否可以达到,是否有权限对文件进行读取操作
        */
        /* 接口职责 :
        */

        return null;
    }







    public void restoreVersionTo(Long versionId , Path path) {
        /* 职责实现 :
            实现Repo承诺的 将其备份产生的 指定的历史版本整体 还原到 指定路经下的操作 .
        */
        /* 接口释意 :
        */
        /* 接口职责 :

        */



    }

    public void removeSelf() {
        /* 职责实现 :
            实现Repo承诺的 删除 自身 , 彻底停止 对于影射的仓库的维护 , 并且删除Version数据的操作
        */
        /* 接口释意 :

        */
        /* 接口职责 :
            删除自身所持有的任何数据,包括文件系统中的chunk仓库 , 并且调用Version删除历史数据和自身 . 销毁自身 .
        */

    }


    public void removeVersion(Long versionId){
        /* 职责实现 :  实现Repo承诺的 删除备份产生的指定历史版本

        */
        /* 接口释意 :

        */
        /* 接口职责 :
            将Version从数据库中实例化后,调用其删除操作 , 并且维护 chunk仓库 . 
        */


    }

    private Version LazyLoadVersion(Long versionId) {
        /* 职责实现 : 实现Repo Version的 lazyLoad

        */
        /* 接口释意 :

        */
        /* 接口职责 :

        */

        return null ;
    }


    private void unLoadVersion() {
        /* 职责实现 :
            实现Repo Version的 lazyLoad 后卸载 .

        */
        /* 接口释意 :
            在每个Repo内每个操作加载了Version后 , 在操作结束时 ,
            一定要对Version进行卸载 , 以结束其生命周期 , 绝对不可以让Version 活到 操作结束之后 . 否则会违反Version的生命周期原则 ,
            造成很严重的泄漏问题 .
        */
        /* 接口职责 :
            将Repo当前持有的Version实例全部 持久化 卸载 销毁 .
        */


    }




}




















