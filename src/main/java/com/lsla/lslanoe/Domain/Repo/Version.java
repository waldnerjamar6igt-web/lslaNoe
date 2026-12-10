package com.lsla.lslanoe.Domain.Repo;

import java.nio.file.Path;




/* 组件释意 :
    因为对于性能的考虑 , 将其从Repo中分离 . 在语义和思维逻辑上是Repo的一部分 .
    Version 是 其上级repo 在 备份其影射的目标 产生的历史版本 在内存中的单例影射 .  本质上较重 .
*/
/* 持有的数据 :
    持有其所对应的历史下的 文件结构 , 文件的基本数据metaData , 并且持有每个文件切片后的chunk顺序表,因此具有将其还原的能力 ,
    但因为同一个Repo下的不同Version共用Repo所持有的chunk仓库(Repo才是chunk仓库的持有者), 所有Version的还原得借助Repo .
*/
/* 拥有的状态 :

*/
/* 职责和边界 :
    在Repo的协助下 , 将Version整体还原到指定路径下 .
    被Repo调用 , 删除自身, 即删除历史 .
*/

public class Version {



    public void restoreTo(Path Targetpath, Path chunkRepoPath) {

        /* 职责实现 :
            实现Version承诺的 将Version整体还原到指定路径下 .(需要Repo调用和协助)
        */
        /* 接口释意 :

        */
        /* 接口职责 :

        */


    }

    public void removeSelf() {
        /* 职责实现 :
            删除自身, 即删除历史 . (在Repo调用下)
        */
        /* 接口释意 :
            
        */
        /* 接口职责 :

        */


    }






}











