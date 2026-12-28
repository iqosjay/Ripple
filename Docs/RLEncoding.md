# Ripple Language 紧凑编码

2026-12-28 · 第 3 层已上线 · [请求、响应与完整往返字节对比](RLBytes.md) · [部署记录](Deployment.md)

**保持业务值不变，按字段选择传输编码。** [编译器](../Language/compiler/src/generator.rs)为每个布局生成读写逻辑，双方通过同一份 [RL 声明](../Protocol/ripple/v1/) 约定编码。层号在连接初始化时绑定。4 B 大端长度头、构造器与枚举 ID、时间戳、消息键、附件分片偏移和字符串补齐规则不变。参见 [RL 语言定义](../Language/README.md)、[通信协议](Protocol.md)与[存储边界](Database.md)。

## 1. 实际采用的字段

| 声明 | 第 3 层改动 | 依据 |
| --- | --- | --- |
| [receiptSummary](../Protocol/ripple/v1/receipt.rl) | 三个计数改为 `varuint` | [私聊](../Server/src/repository/message_state.rs)均为 0 或 1。[群聊](../Server/src/repository/group_management.rs)按发送时的成员期排除作者，当前上限 127 |
| [pageRequest](../Protocol/ripple/v1/common.rl)、[getUpdates](../Protocol/ripple/v1/sync.rl) | `limit:varuint` | 常用 40、64 各占 1 B，128、129 各占 2 B |
| [conversation](../Protocol/ripple/v1/conversation.rl) | `unread_count:varulong`，`muted` 使用已有位图的第 2 位 | 计数小于 128 时两项共省 11 B，保留 u64 全值域 |
| [group](../Protocol/ripple/v1/group.rl) | `pending_count`、`unread_count` 使用 `varuint` | 列表中逐群出现；小于 128 时每群省 6 B |
| [dialogState、syncDialogsResponse](../Protocol/ripple/v1/conversation.rl) | 置顶、免打扰、归档共用位图；同步的 more、conflict 共用另一位图 | 每条状态省 8 B，每个同步响应另省 4 B |
| [helloResponse](../Protocol/ripple/v1/auth.rl) | 三个能力开关共用位图 | 每次连接省 8 B，首个请求布局不变 |

### 回执键只发送一次

[服务端发送](../Server/src/network/receipts.rs)在写入第 3 层连接之前核对嵌套回执键与父消息键一致，随后省略嵌套键。每条收到的消息省下 4 B 构造器与两个 8 B 标识。作用范围包括私聊和群聊历史、会话预览、同步响应与推送。第 1、2 层仍带完整键。独立已读、送达及回执变更继续携带完整键。

[三端共用校验](../Client_Core/src/validation.rs)检查父消息的会话号、消息号、作者和收件人，拒绝嵌套回执重复携带键。已读响应逐条匹配请求的消息号、会话和用户，拒绝遗漏或重复。省略嵌套键只影响发送副本，数据库中的身份信息不变。

## 2. 对照样例

```text
receiptSummary recipients:uint delivered:uint read:uint = ReceiptSummary;
@recode(3) receiptSummary recipients:varuint delivered:varuint read:varuint = ReceiptSummary;
```

取 recipients = 56、delivered = 20、read = 20。CRC32 按规范化签名计算，不包含层注解和末尾分号。第 1、2 层与第 3 层分别编码如下。

```text
B5 C8 92 19 | 38 00 00 00 | 14 00 00 00 | 14 00 00 00
4E 96 AD 87 | 38          | 14          | 14
```

单份汇总从 16 B 降至 7 B，减少 56.25%。只有作者视角包含汇总。对当前计数范围内的历史响应，发送 S 条、收到 R 条时，节省量为 `9 × S + 20 × R` 字节。计数增大后变长整数可能多占字节。

### 单向完整帧

[合成样本](../Protocol/tests/check_compact.py)使用 12 字节 UTF-8 正文、16 字节客户端消息标识、空游标、已送达且已读的回执，无提及或附件。会话列表含 64 条预览，收发各半，未读数为 0 至 63。计入长度头和 RPC 外层，不计 TLS、TCP 和 IP。数值来自独立 Python 编解码，未采集用户数据。

| 场景 | 第 2 层 | 第 3 层 | 降幅 |
| --- | ---: | ---: | ---: |
| 64 条私聊，全部收到 | 9,524 B | 8,244 B | 13.44% |
| 64 条私聊，收发各半 | 8,500 B | 7,572 B | 10.92% |
| 64 条私聊，全部自己发送 | 7,476 B | 6,900 B | 7.70% |
| 40 条群聊，自己发 2 条 | 5,908 B | 5,130 B | 13.17% |
| 64 条会话预览 | 12,592 B | 10,960 B | 12.96% |
| getUpdates 请求，limit = 64 | 36 B | 33 B | 8.33% |
| 64 KiB 上传分片 | 65,592 B | 65,592 B | 0% |

### 保留一个易懂的对照样例

[教学 User](../Language/examples/user.rl) 取 `id = 56`、`first_name = "Roy"`、`last_name = "Li"`。它与[正式用户资料](../Protocol/ripple/v1/user.rl)的字段不同。

| 逐步改变的条件 | 对象长度 |
| --- | ---: |
| 当前 RL，4 B 构造器 ID、4 B int、两个各占 4 B 的字符串 | 16 B |
| 仅为这个非负样例把 ID 改用显式无符号变长编码 | 13 B |
| 再假设移除字符串局部补零，`Li` 少 1 B | 12 B |
| 再假设调用处已经唯一确定具体构造器，可省去 4 B ID | 8 B |

作为参照，同一组值用 Protobuf 的 `int32`、`string`、`string`，字段编号依次为 1、2、3，得到 11 B。最后一行的 8 B 依赖三项变化。教学 `User` 同时允许 `user` 与 `noUser`，一般的 `User` 返回值不能直接去掉 ID。

## 3. 变长整数

| RL 声明 | Rust 值 | 线上的表示 |
| --- | --- | --- |
| `int / uint`、`long / ulong`（现有） | i32 / u32、i64 / u64 | 继续使用小端定长 4 B 或 8 B |
| `varuint` | u32 | 无符号 Varint，1–5 B |
| `varulong` | u64 | 无符号 Varint，1–10 B |

支持必填与可选标量。编译器拒绝将紧凑标量直接用作 Vector 元素或 box 参数。数值类型与编码方式分开保存，业务层无需包装类型。若将来确有大量接近零的负数，再单独评估 ZigZag + Varint，并覆盖正负极值。

### 读写约定

按无符号 [Base 128 Varint](https://protobuf.dev/programming-guides/encoding/#varints) 编码。每次取低 7 位，余下的数右移 7 位。若仍有后续分组，当前字节最高位置 1。读端按 0、7、14… 位累积低 7 位，遇到最高位为 0 的字节即停止。零也写一个字节。

```text
0            → 00
56           → 38
127          → 7F
128          → 80 01
150          → 96 01
16,383       → FF 7F
16,384       → 80 80 01
268,435,456  → 80 80 80 80 01
u32::MAX     → FF FF FF FF 0F
u64::MAX     → FF FF FF FF FF FF FF FF FF 01
```

- `96 01` 的低 7 位依次为 22 和 1，合并得 `22 + (1 << 7) = 150`。连续输入 `96 01 38` 应依次读出 150、56。
- 仅接受最短表示。拒绝截断的 `80`、冗长的 `80 00` 和 `81 00`。u32 第 5 字节不得大于 `0F`，u64 第 10 字节不得大于 `01`。在移位前检查上限，禁止溢出或读入下一个字段来凑数。
- 变长整数后不补零。原有字符串与字节串仍按**自身长度头加内容**补齐至 4 B 的倍数，不按整个流的位置补齐。后续定长字段可从非对齐偏移开始，按字节读取。
- 选型时统计各长度占比。u32 在 `2²¹` 起占 4 B，在 `2²⁸` 起占 5 B。u64 在 `2⁴⁹` 起占 8 B，在 `2⁵⁶` 起至少占 9 B。用 `Σ(各字节长度 × 对应样本数) ÷ 样本数` 算平均开销，再与 4 B 或 8 B 比较。

## 4. 状态位与保留项

### 区分状态位和存在位

[会话声明](../Protocol/ripple/v1/conversation.rl)中两个相似的对象对布尔值有不同要求。

| 场景 | 可行做法 | 必须保留的语义 |
| --- | --- | --- |
| `dialogState` 的 `pinned / muted / archived` | 三个现有 `Bool` 各占 4 B。使用 `flags.n?true`，三项共用一个 4 B 位图，可省 8 B | 每个字段只有开、关两态。新语法直接生成 bool，置位不再写入额外值 |
| `dialogPatch` 的同名字段 | 保留 `flags.n?Bool`，其中 n 对应存在位，字段出现后再读写 4 B 的 Bool | 省略表示不改，传 false 表示关闭，传 true 表示开启。`setMute.muted`、入群审批的 `accept` 同理 |

`flags:#` 同时容纳状态位和存在位，统一检查 0–31 的位号、冲突与未知位。`dialogState` 使用 0、1、2 位表示置顶、静音、归档。置顶与归档为真时，位图为 `05 00 00 00`。只为一个普通布尔值新增 4 B 位图并不省空间。

### 其他候选项与保留项

- **字符串与字节串**　现行短长度头占 1 B，长度从 254 起用 `FE` 加 3 B 小端长度，尾部补 0–3 B。先统计短文本、中文、表情和附件描述的补零占比。若值得，再以独立编码做无填充对照，仍按 UTF-8 字节计长。不要顺带改变第一轮的字符串逻辑。
- **省略构造器 ID**　仅在声明能唯一确定具体构造器和布局时评估。`box<T>` 只改变 Rust 堆分配。像 [SyncEventUpdate](../Protocol/ripple/v1/sync.rl) 这样有多个分支的类型仍需判别信息。未知分支没有独立长度，不能靠猜测跳过。若业务要求可跳过，另行设计长度边界及跳过后的同步语义。
- **短编号**　保留规范化签名生成的 32 位 CRC32。高位分散的 ID 直接改成 Varint 可能变成 5 B。短编号方案需要稳定映射、冲突检查、永久禁止复用和版本协商，优先级低。
- **内存分配**　[列表解码](../Language/runtime/src/lib.rs)已按元素数预留空间，[编码器](../Language/runtime/src/encoder.rs)初始容量受写入上限与 128 B 中较小者限制。若实测存在反复扩容，再按常见帧长评估预留策略，避免对每帧预分配 1 MiB。

## 5. 分层与验收

- `@since(n)` 继续只允许在尾部追加字段。`@recode(n)` 要求同名低层布局已经存在，只改变序列化方式，不能改变字段值类型、可选性、顺序或原有存在位编号。新签名必须有独立 ID。每个布局使用自己的 [JSON 字段描述](../Language/compiler/src/generator.rs)。
- [运行库](../Language/runtime/src/)在写入时检查总长度，读取时检查末组上限、最短表示和截断。保留 1 MiB 网络帧上限、列表数量上限和现有分配预算。普通 Rust `u32`、`u64` 的 Wire 实现保持定长。
- **契约**　复算 193 个 ID，原有 185 个不变，新增 8 个无冲突。使用 Release 版 rlc 生成的描述运行 [Python 契约检查](../Protocol/tests/check_protocol.py)，覆盖三层 47 对 RPC、[12 组双向帧大小](RLBytes.md)、位图、三态补丁与非法变长整数。[服务端测试](../Server/src/network/receipts.rs)独立核对混合私聊历史的响应大小。
- **运行**　Rust 工作区、[运行库边界](../Language/runtime/src/varint_tests.rs)、[协议测试](../Protocol/rust/tests/compact.rs)和六组隔离 MySQL 联调通过。回环与公网 7444 均验证三个平台标识各自使用三层协议的初始化、心跳和未登录拒绝。见[部署记录](Deployment.md)。
- **待测性能**　固定设备、构建参数与合成数据，分别比较第 2、3 层的编码与解码 P50、P95 和分配次数。体积降幅不能推导客户端响应速度。
