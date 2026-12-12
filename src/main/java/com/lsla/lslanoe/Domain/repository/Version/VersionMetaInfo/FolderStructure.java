package com.lsla.lslanoe.Domain.repository.Version.VersionMetaInfo;

import java.nio.file.Path;
import java.nio.file.attribute.PosixFilePermission;
import java.time.Instant;
import java.util.List;
import java.util.Objects;
import java.util.Set;

/* 组件释意 :
    FolderStructure 是 Repo 的某个特定 Version 下的**文件夹结构**在内存中的实例投影 .
    它是 Version 的子组件 : 一个 Version 由一棵 FolderStructure 与若干个 File 共同构成 ,
    二者合起来构成"一个历史版本的全貌" , 使该 Version 具备还原的能力 .
    原话 : "folderStruction : data struction is a tree , every Node is a symbol of each folder ,
    node have the folder's meta data . tree's struction and order are the folder's struction and order" .
    因此本类是一棵树 , 每个节点(即每个文件夹)各自持有自己的原文件属性 .
*/
/* 影射的数据 :
    一 , 该文件夹在备份时刻的原文件属性
        即这个目录本身是什么样 : 最后修改时间 , POSIX 权限位 , 属主与属组 .

    二 , 该文件夹在目录树中的位置与层次
        即这个目录叫什么 , 下面挂着哪些子目录 .
        原话 : "tree's struction and order are the folder's struction and order" .
        保留逐层的子节点对象 , 而不是拍平成一维的路径列表 , 是因为每个节点都必须持有自己的 metaData .

    **根节点的相对路径为空** : 目标树扫描产出的根节点代表备份目标根本身 ,
    它不是目标树中的某个子目录 , 而是被扫描的起点 .
    其下各级子目录的相对路径以目标根本身为基准 , 不含目标根的目录名 .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    职责 :
    1. 为 Version 的还原提供文件夹结构与各文件夹的原文件属性 ,
       使 Version 能够重建出与备份时刻一致的目录形态 .
    2. 承载目录的层次与顺序 , 供 Version 按层次重建目录 .
    3. 把自身的目录结构输出到指定的路径下 . 这是它参与"整体 Version 还原"的方式 ,
       由 Version 先调用本类的输出接口 , 再逐个调用各 File 的输出接口 , 从而完成整个版本的还原 .
    边界 :
    1. **本类的调用者是 Version** . 本类作为 Version 的子组件 ,
       由 Version 的静态扫描方法产出 , 并被 Version 调用以实现整体的版本还原 .
    2. 本类的输出动作限于目录本身 . 它不写文件 , 也不触碰 chunk .
    3. 本类不读写数据库 , 不认识 Repo .
    4. 本类不认识 chunk , 不涉及 chunk 的引用与存储 .
    5. 本类不含文件 . 文件由 Version 与 File 承载 , 二者在还原时按相对路径对齐 .
    6. 本类不负责扫描 . 它只承载扫描的结果 ,
       遍历目标树并组装本结构是 Version 的静态扫描方法的职责 .
*/
/* 一致性 :
    **本类是一次只读的** , 它不持有任何运行期变化的状态 ,
    故并发上没有可争的东西 .
    一 , **它没有竞写问题** :
        其全部字段在构造时定下 , 此后只读 ;
        各 FolderStructure 节点互不引用 , 各自独立 .
    二 , **但它参与还原的原子性** :
        还原时 , 本类的输出分成两步 ——
        先建立各级目录 , 再在全部文件写完之后恢复目录属性 .
        **这两步必须分开** :
        若建目录时就恢复属性 , 只读目录会妨碍其下文件的写入 ;
        故先建结构 , 后恢复属性 , 且恢复的顺序是由深至浅 .
        原话 : "目录属性在此一次性恢复完毕 —— 因为本接口只建立目录 ,
                之后写入文件时若目录为只读会妨碍写入" .
    三 , **本类不保证还原的原子性** :
        还原是往目标目录逐层建目录 , 中途失败会留下还原了一半的目录 ;
        这与"删除"不同 : 删除有伪删除兜底 ,
        而还原本就是往目标目录写 , 失败时重跑一次即可 .
*/
public class FolderStructure {

    /* 该文件夹相对于备份目标根的相对路径 . */
    private final Path relativePath;

    /* 该文件夹在备份时刻的最后修改时间 . 还原时据此恢复 . */
    private final Instant lastModifiedTime;

    /* 该文件夹的 POSIX 权限位 . 还原时据此恢复 . 不支持 POSIX 时为空集 . */
    private final Set<PosixFilePermission> permissions;

    /* 该文件夹在备份时刻的属主用户名 . 不支持属主的系统上为 null . */
    private final String owner;

    /* 该文件夹在备份时刻的属组组名 . 不支持属组的系统上为 null . */
    private final String group;

    /* 该文件夹直属子文件夹的实例投影列表 . 保持顺序 , 顺序即树的顺序 . 每个子节点各自持有自己的原文件属性 . */
    private final List<FolderStructure> children;

    /* 职责实现 :
        构造一个文件夹结构的内存投影 .
    */
    /* 接口释意 :
        输入该文件夹的相对路径 , 原文件属性 , 直属子文件夹的实例投影列表 .
    */
    /* 接口职责 :
        建立本文件夹的结构依据 , 使 Version 得以按层次重建目录并恢复各目录的原文件属性 .
    */
    public FolderStructure(Path relativePath, Instant lastModifiedTime,
            Set<PosixFilePermission> permissions, String owner, String group,
            List<FolderStructure> children) {
        this.relativePath = Objects.requireNonNull(relativePath, "relativePath");
        this.lastModifiedTime = Objects.requireNonNull(lastModifiedTime, "lastModifiedTime");
        this.permissions = permissions == null ? Set.of() : Set.copyOf(permissions);
        this.owner = owner;
        this.group = group;
        this.children = List.copyOf(children);
    }

    public Path getRelativePath() {
        return relativePath;
    }

    public Instant getLastModifiedTime() {
        return lastModifiedTime;
    }

    /* 职责实现 :
        暴露该文件夹的 POSIX 权限位 .
    */
    /* 接口释意 :
        无输入 , 输出权限位集合的只读视图 .
    */
    /* 接口职责 :
        供 Version 在还原时恢复权限 .
    */
    public Set<PosixFilePermission> getPermissions() {
        return permissions;
    }

    public String getOwner() {
        return owner;
    }

    public String getGroup() {
        return group;
    }

    /* 职责实现 :
        暴露本文件夹的直属子文件夹 .
    */
    /* 接口释意 :
        无输入 , 输出直属子文件夹实例投影的只读视图 .
    */
    /* 接口职责 :
        供 Version 按层次重建目录结构 , 并逐层恢复各目录的原文件属性 .
    */
    public List<FolderStructure> getChildren() {
        return children;
    }

    /* 职责实现 :
        把本目录结构输出到指定的路径下 .
    */
    /* 接口释意 :
        输入该版本文件夹结构的输出根目录 .
    */
    /* 接口职责 :
        逐层建立各个文件夹 , 并恢复各文件夹在备份时刻的原文件属性 .
        目录属性在此一次性恢复完毕 —— 因为本接口只建立目录 , 之后写入文件时若目录为只读会妨碍写入 ,
        故属性的恢复交由 outPutFolderMetaData 在全部文件写入之后执行 .
    */
    public void outPutFolderStructureTo(Path path) throws java.io.IOException {
        Objects.requireNonNull(path, "path");
        outPutStructureTo(path);
    }

    /* 职责实现 :
        逐层建立各个文件夹 , 不恢复其属性 .
    */
    /* 接口释意 :
        输入该版本文件夹结构的输出根目录 .
    */
    /* 接口职责 :
        递归建立本文件夹及其各级子文件夹 .
    */
    private void outPutStructureTo(Path path) throws java.io.IOException {
        Path dir = path.resolve(relativePath);
        java.nio.file.Files.createDirectories(dir);
        for (FolderStructure child : children) {
            child.outPutStructureTo(path);
        }
    }

    /* 职责实现 :
        恢复本目录结构中各文件夹的原文件属性 .
    */
    /* 接口释意 :
        输入该版本文件夹结构的输出根目录 .
    */
    /* 接口职责 :
        在全部文件写入完毕之后 , 由深至浅地恢复各目录的属性 ,
        使只读目录不会妨碍其下文件的写入 , 而最终结果与原目录一致 .
        递归顺序为先子后己 , 即由深至浅 .
    */
    public void outPutFolderMetaData(Path path) throws java.io.IOException {
        Objects.requireNonNull(path, "path");
        for (FolderStructure child : children) {
            child.outPutFolderMetaData(path);
        }
        Path dir = path.resolve(relativePath);
        if (lastModifiedTime != null) {
            java.nio.file.Files.setLastModifiedTime(dir,
                    java.nio.file.attribute.FileTime.from(lastModifiedTime));
        }
        if (!permissions.isEmpty()) {
            try {
                java.nio.file.Files.setPosixFilePermissions(dir, permissions);
            } catch (java.io.IOException | UnsupportedOperationException e) {
                /* 权限恢复失败不影响还原的其余部分 . */
            }
        }
    }

}
