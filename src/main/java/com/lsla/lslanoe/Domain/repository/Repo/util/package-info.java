/* 包释意 :
    **Repo 专属的静态工具** .
    它们都是**无状态的** : 只持有常量与静态方法 ,
    不需要被谁构造 , 谁持有 , 谁传递 .
    原话 : "如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" ;
           "如果需要静态函数作工具调用的话 , 放在 Repo下你子创建的包里面" .

    **本包的边界** :
    本包只服务于 Repo ;
    Repo 与 Version 共同需要的工具 , 归 common 包 .
*/
package com.lsla.lslanoe.Domain.repository.Repo.util;
