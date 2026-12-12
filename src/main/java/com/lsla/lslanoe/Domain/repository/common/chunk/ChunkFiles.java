package com.lsla.lslanoe.Domain.repository.common.chunk;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Comparator;
import java.util.stream.Stream;

/* 组件释意 :
    chunk 文件仓库的文件系统操作 .
    这是一个**无状态的静态工具类** : 它不持有任何数据 ,
    只提供"往 chunk 仓库里放一块" , "从 chunk 仓库里取一块" ,
    "把整个 chunk 仓库删掉"这几个纯动作 .
    **它为何是静态方法 , 而非一个对象** :
    它的全部操作都是"给定路径 , 做一件事" ,
    既不需要被谁持有 , 也不需要谁替它保存状态 ;
    做成对象 , 反而要求有人去构造它 , 去持有它 , 去传递它 ,
    全是无谓的耦合 .
    原话 : "不需要chunkManager这些东西本质上 , Version和Repo内部只需要持有影射的数据即可 ,
            不需要用什么 engine和 manager帮助其管理其数据 ,
            如果需要函数性质操作的话 , 可以借助 无状态的工具类的静态函数 解决" .
    **它取代了原 ChunkManager 的文件侧职责** :
    原设计里 , chunk 文件仓库的路径归 ChunkManager 独占 ,
    因为只有它需要知道那条路径 ;
    现改为 : **路径由调用方给出** ,
    本类只是"拿到路径去做事" , 自己不持有 .
    路径作为参数传递 , 反而使"谁在用哪条仓库"一目了然 ,
    不必再靠"谁持有它"来划定作用域 .
    **它不持有任何引用关系 , 也不认识版本与身份** :
    那是数据库一侧的事 , 归 Mapper .
    原话 : "他的边界就是 清理无头chunk单靠其一个无法完成" .
*/
/* 影射的数据 :
    无 . 本类不持有任何数据 . chunk 仓库的路径由调用方以参数给出 .
*/
/* 拥有的状态 :
    无 .
*/
/* 职责和边界 :
    1. 把一批 chunk 写入指定的 chunk 仓库 .
    2. 从指定的 chunk 仓库读回一个 chunk 的字节 .
    3. 列出仓库中有哪几个 chunk .
    4. 删除仓库中的单个 chunk .
    5. 删除整个 chunk 仓库 .
    6. 边界 : **不触碰数据库 , 不认识引用关系 , 不认识身份 , 不认识版本** .
    7. 边界 : **不判断 chunk 是否该被删除** .
       "哪些 chunk 已经无人需要"要问表1 , 那是数据库一侧的事 ;
       本类只管"把这个文件删掉" .
    8. 边界 : **不保证批量操作的原子性** .
       一次要删很多文件 , 中途失败会留下删了一半的状态 ;
       彻底解决要靠上层把整批删除放进一个事务 , 那需要与 Mapper 协调 .
*/
public final class ChunkFiles {

    private ChunkFiles() {
    }

    /* 职责实现 :
        把一批 chunk 写入指定的 chunk 仓库 .
    */
    /* 接口释意 :
        输入 chunk 仓库路径 , 以及"chunk 哈希 -> 该 chunk 的字节"的映射 .
    */
    /* 接口职责 :
        **本方法把一批 chunk 写入 chunk 仓库** :
        备份期间新切出的 chunk 由各 File 直接写入 ,
        不再经由任何暂存区 ;
        一次备份作废 , 磁盘上会留下已写入的 chunk 文件 ,
        它们因事务回滚而没有引用 , 靠一次无头 chunk 扫描回收 .
        **写入前先建目录** : chunk 仓库可能尚不存在 .
        **先写临时文件 , 再原子改名** :
        直接写目标名 , 若中途断电 , 会留下一个半截的 chunk 文件 ,
        而它的哈希却已被登记进引用表 —— 那是一份内容与身份不符的数据 ,
        还原时会读出错内容 , 且极难察觉 ;
        改名的原子性保证 : 要么文件完整 , 要么根本不存在 .
    */
    /* 一致性 :
        竞写 : **存在** . 同一块内容可能被多个文件并发切出 ,
               谁先写谁算数 , 后来者必须看到文件已完整 ,
               否则会读到半截内容 .
               故本方法必须以"临时文件 + 原子改名"落盘 ,
               使读者要么看不到 , 要么看到完整的 .
        原子性 : **不涉及跨 chunk 的原子性** .
               本方法逐个文件写入 , 中途失败会留下"部分已写"的状态 ;
               整批的原子性由上层承担 ,
               它在全部文件都成功之后才去登记引用关系 .
               顺序很要紧 : **先文件 , 后引用** .
               若顺序反了 , 就会出现"引用已登记 , 文件却没写全"的悬挂状态 .
    */
    public static void writeChunks(Path chunkRepoPath, java.util.Map<String, byte[]> chunks)
            throws IOException {
        Files.createDirectories(chunkRepoPath);
        for (java.util.Map.Entry<String, byte[]> entry : chunks.entrySet()) {
            writeOne(chunkRepoPath, entry.getKey(), entry.getValue());
        }
    }

    /* 职责实现 :
        把一个 chunk 写入指定的 chunk 仓库 .
    */
    /* 接口释意 :
        输入 chunk 仓库路径 , chunk 哈希 , 以及该 chunk 的字节 .
    */
    /* 接口职责 :
        以"临时文件 + 原子改名"的方式落盘 , 保证读者不会读到半截内容 .
    */
    /* 一致性 :
        竞写 : 存在 . 见 writeChunks .
        原子性 : 单个 chunk 之内是原子的 —— 文件要么完整 , 要么不存在 .
    */
    public static void writeOne(Path chunkRepoPath, String chunkHash, byte[] content)
            throws IOException {
        Files.createDirectories(chunkRepoPath);
        Path target = chunkRepoPath.resolve(ChunkNaming.chunkFileName(chunkHash));
        /* 临时文件与目标同目录 , 改名才是原子的 .
           放在同一文件系统内 , 改名才是原子的 . */
        Path temp = Files.createTempFile(chunkRepoPath, chunkHash + ".", ".tmp");
        try {
            Files.write(temp, content);
            try {
                Files.move(temp, target, java.nio.file.StandardCopyOption.REPLACE_EXISTING,
                        java.nio.file.StandardCopyOption.ATOMIC_MOVE);
            } catch (java.nio.file.AtomicMoveNotSupportedException e) {
                /* 该文件系统不支持原子改名 , 退而求其次 : 改为覆盖写 .
                   此时仍有半截文件的风险 , 故记录在案 . */
                Files.move(temp, target, java.nio.file.StandardCopyOption.REPLACE_EXISTING);
            }
        } finally {
            Files.deleteIfExists(temp);
        }
    }

    /* 职责实现 :
        从指定的 chunk 仓库读回一个 chunk 的字节 .
    */
    /* 接口释意 :
        输入 chunk 仓库路径与 chunk 哈希 , 输出该 chunk 的字节 .
    */
    /* 接口职责 :
        为还原提供 chunk 内容 . 还原方据此把 chunk 依序拼回原文件 .
        文件不存在时抛出 IOException , 由调用方决定如何处置 .
    */
    /* 一致性 :
        竞写 : **存在但已被消除** .
               读者与写者可能同时针对同一个 chunk ;
               但由于写入是"临时文件 + 原子改名" ,
               读者要么读到旧版本 , 要么读到新版本 , 不会读到半截 .
               而同一 chunk 的内容恒定 , 故两版内容必然相同 .
        原子性 : 单个 chunk 的读取是原子的 .
    */
    public static byte[] readChunk(Path chunkRepoPath, String chunkHash) throws IOException {
        Path target = chunkRepoPath.resolve(ChunkNaming.chunkFileName(chunkHash));
        return Files.readAllBytes(target);
    }

    /* 职责实现 :
        列出本 chunk 仓库中实际存在的全部 chunk 哈希 .
    */
    /* 接口释意 :
        输入 chunk 仓库路径 , 输出其中全部 chunk 的哈希集合 .
    */
    /* 接口职责 :
        为"清无头 chunk"提供判据的一侧 :
        与 listLiveChunkHashes 相减 , 即得无主的 chunk .
        **它列的是磁盘上的事实** , 不是内存镜像 ;
        内存镜像只记着"成功备份过的 chunk" , 失败备份留下的文件它看不见 .
        原话 : "cause chunkRepo's each chunk named chunkHash.chunk . it's easy to find and search.
                which chunk in chunkRepo don't hit the chunkHashList get cleaned" .
        **命名以 ChunkNaming 为准** : 文件名直接就是 chunkHash , 不带后缀 ,
        故反解即得哈希本身 .
        仓库目录不存在时 , 返回空集 .
    */
    /* 一致性 :
        竞写 : **存在** . 列目录期间可能有备份在写入新 chunk ;
               故列出的结果是一个时刻的快照 ,
               据此作出的删除决定必须紧接着执行 .
        原子性 : 单次查询是原子的 .
    */
    public static java.util.Set<String> listChunkHashes(Path chunkRepoPath) throws IOException {
        throw new UnsupportedOperationException("chunk 仓库列举实现待补");
    }

    /* 职责实现 :
        删除 chunk 仓库中的单个 chunk 文件 .
    */
    /* 接口释意 :
        输入 chunk 仓库路径与 chunk 哈希 , 输出该文件此前是否存在 .
    */
    /* 接口职责 :
        **它只管物理文件 , 不管引用关系** :
        删除引用关系是数据库一侧的事 , 必须**先做** ;
        顺序反了 , 就会留下"表里还指着 , 文件却没了"的悬挂引用 .
        **在逐 chunk 清理的循环里绝不可用 deleteWholeRepo** :
        后者会把整个 chunk 仓库删光 ,
        而那一次清理要清的只是其中无主的那几块 .
        文件不存在时 , 返回 false , 不报错 .
    */
    /* 一致性 :
        竞写 : **存在** . 若此刻正有备份在写入同一个 chunk ,
               那个文件会被一并删掉 .
               故调用方必须保证此刻没有活跃的备份 ,
               并保证"先清引用 , 后删文件" .
        原子性 : 单个文件删除是原子的 .
    */
    public static boolean deleteOne(Path chunkRepoPath, String chunkHash) throws IOException {
        throw new UnsupportedOperationException("chunk 文件删除实现待补");
    }

    /* 职责实现 :
        删除整个 chunk 仓库 .
    */
    /* 接口释意 :
        输入 chunk 仓库路径 .
    */
    /* 接口职责 :
        **它只管物理文件 , 不管引用关系** :
        删除引用关系是数据库一侧的事 , 必须**先做** ;
        顺序反了 , 就会留下"表里还指着 , 文件却没了"的悬挂引用 .
        上层负责把这两步排好次序 , 本类只执行其中物理的那一步 .
        仓库目录不存在时 , 视作已经删过 , 不报错 .
    */
    /* 一致性 :
        竞写 : **存在** . 若此刻正有备份在写入 chunk , 那些文件会被一并删掉 .
               故调用方必须保证此刻没有活跃的备份 .
        原子性 : **不保证** . 逐个文件删除 , 中途失败会留下删了一半的状态 .
               但这不会造成悬挂引用 —— 因为引用关系是先清的 ,
               残留的只是无人引用的垃圾文件 , 靠一次全量清除即可回收 .
               这正是"宁可先删文件 , 后清引用"的理由 :
               最坏只留下可回收的垃圾 , 而反过来则是永久损坏 .
    */
    public static void deleteWholeRepo(Path chunkRepoPath) throws IOException {
        if (!Files.exists(chunkRepoPath)) {
            return;
        }
        try (Stream<Path> paths = Files.walk(chunkRepoPath)) {
            paths.sorted(Comparator.reverseOrder()).forEach(p -> {
                try {
                    Files.deleteIfExists(p);
                } catch (IOException e) {
                    throw new java.io.UncheckedIOException(e);
                }
            });
        } catch (java.io.UncheckedIOException e) {
            throw e.getCause();
        }
    }

}
