# Ripple Language 编码优化建议

2026-12-28 · 设计提案 · 基于当前工作区的 RL 第 2 层

**建议先用消息回执汇总做一次小范围对照。** 给 RL 增加显式的无符号变长整数，保留现有定长类型。先在独立样例中验证，再根据完整消息的体积和编解码耗时决定哪些字段值得改。本文只记录方案，没有修改协议，也没有性能实测结果。

**接手入口**　先对照 [RL 语言定义](../Language/README.md)、[当前层号](../Protocol/ripple/v1/common.rl)和[通信协议](Protocol.md)。若本机仍只有 `.proto`，先取得包含 `Language/`、`Protocol/ripple/v1/*.rl` 与配套测试的工作区版本。本次评估只针对 RL。

## 1. 为什么要让业务选择编码

给 `ArrayList` 预留 20 个位置，值不值得取决于列表平时有多长。一个上限为 20、通常只有 1 项的列表，和一个几乎每次都有 20 项的列表，适合的初始容量可能不同。编码也是如此。两个 Rust 字段同为 `u64`，一个表示未读条数，一个表示由两个用户编号拼出的会话 ID，常见数值的大小完全不同。

**在写 `.rl` 时按字段决定编码。** 双方从同一份声明生成读写代码。变长字段的实际字节数随值变化，解码方式始终由声明确定。禁止写端根据本次数值自行切换定长和变长，否则读端不知道下一个字段从哪里开始。

### 优先级与依据

| 字段 | 现有业务依据 | 初步建议 |
| --- | --- | --- |
| [receiptSummary](../Protocol/ripple/v1/receipt.rl) 的 `recipients / delivered / read` | [私聊回执](../Server/src/repository/message_state.rs)各计数为 0 或 1。[群人数上限](../Server/src/service/group_service.rs)为 128，[群消息汇总](../Server/src/repository/group_management.rs)按发送时的成员期排除作者 | 首选试验。正常计数在 0–127，每项可由 4 B 减至 1 B。保留完整 u32 取值范围 |
| [pageRequest.limit](../Protocol/ripple/v1/common.rl)、[getUpdates.limit](../Protocol/ripple/v1/sync.rl) | [聊天分页](../Client_Core/src/chat.rs)使用 40、64、128、129，[同步轮询](../Client_Core/src/lib.rs)使用 64 | 适合变长。40、64 各 1 B，128、129 各 2 B。只改同步请求的 limit 时，函数体从 16 B 变为 13 B |
| [conversation.unread_count](../Protocol/ripple/v1/conversation.rl) | 目前为 `ulong`，每条会话固定 8 B | 先统计未读量分布和列表出现次数。若小值居多，再试 64 位变长编码 |
| [conversation_id、hidden_through](../Protocol/ripple/v1/conversation.rl) | 私聊会话 ID 使用高低各 32 位组合。`hidden_through` 用 −1 表示可见 | 先保持定长。前者可能超过 8 B，后者有符号语义，不能直接改无符号 |
| [chatMessage.created_at](../Protocol/ripple/v1/message.rl)、[receipt.read_at](../Protocol/ripple/v1/receipt.rl) | 项目时间使用 UTC Unix 毫秒，现有 `long` 为 8 B | 保留毫秒精度。当前正毫秒值通常可用 6 B 表达，先确认符号范围与读写成本，不能套用 32 位秒级时间戳的例子 |
| [文件大小、分片偏移](../Protocol/ripple/v1/transfer.rl) | [文件仓库](../Server/src/repository/file_repository.rs)限制单文件 16 MiB，每块 64 KiB | 可省几个字节，但对满载分片影响小。优先评估列表中重复传输的文件描述 |

## 2. 第一组可复算的对照

### 实际协议中的回执

用 `recipients = 56`、`delivered = 20`、`read = 20` 模拟一条群回执。下面第二行是**拟议的独立试验声明**，当前 `rlc` 尚不支持 `varuint`。保留正式声明，避免试验影响业务层号和现有 ID。

```text
receiptSummary recipients:uint delivered:uint read:uint = ReceiptSummary;
receiptSummaryCompact recipients:varuint delivered:varuint read:varuint = ReceiptSummaryCompact;
```

按现有规范化规则去掉末尾分号，对两行签名分别计算 CRC32，再将 ID 按小端写入。下面两行依次对应原布局和候选布局，竖线只用于标记字段边界。

```text
B5 C8 92 19 | 38 00 00 00 | 14 00 00 00 | 14 00 00 00
75 DE 86 D2 | 38          | 14          | 14
```

- 现有对象为 `4 + 4 + 4 + 4 = 16 B`。候选对象为 `4 + 1 + 1 + 1 = 7 B`。两者都含构造器 ID，均不含外层帧与 TLS。
- 每出现一份这样的汇总，节省 9 B，约占该对象的 56.25%。一页若有 64 条消息且每条均携带汇总，可节省 576 B。实际按 `author_summary` 出现次数计算，未携带的消息收益为零。
- 这是布局推算。完整帧仍含消息正文、会话信息及其他字段，不能把 56.25% 当作整页流量降幅，更不能据此推断运行速度。

### 保留一个易懂的对照样例

[教学 User](../Language/examples/user.rl) 取 `id = 56`、`first_name = "Roy"`、`last_name = "Li"`。它与[正式用户资料](../Protocol/ripple/v1/user.rl)的字段不同。

| 逐步改变的条件 | 对象长度 |
| --- | ---: |
| 当前 RL，4 B 构造器 ID、4 B int、两个各占 4 B 的字符串 | 16 B |
| 仅为这个非负样例把 ID 改用显式无符号变长编码 | 13 B |
| 再假设移除字符串局部补零，`Li` 少 1 B | 12 B |
| 再假设调用处已经唯一确定具体构造器，可省去 4 B ID | 8 B |

作为参照，同一组值用 Protobuf 的 `int32`、`string`、`string`，字段编号依次为 1、2、3，得到 11 B。最后一行的 8 B 依赖三项变化。教学 `User` 同时允许 `user` 与 `noUser`，一般的 `User` 返回值不能直接去掉 ID。

## 3. 变长整数的最小设计

| RL 声明 | Rust 值 | 线上的表示 |
| --- | --- | --- |
| `int / uint`、`long / ulong`（现有） | i32 / u32、i64 / u64 | 继续使用小端定长 4 B 或 8 B |
| `varuint`（首轮建议名） | u32 | 无符号 Varint，1–5 B |
| `varulong`（后续建议名） | u64 | 无符号 Varint，1–10 B |

优先只实现标量 `varuint`，验证收益后再扩展。数值类型与编码方式分开保存，避免给业务层引入不必要的包装类型。若将来确有大量接近零的负数，再单独评估 ZigZag + Varint，并覆盖正负极值。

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

## 4. 其他改进单独评估

### 区分状态位和存在位

[会话声明](../Protocol/ripple/v1/conversation.rl)中两个相似的对象对布尔值有不同要求。

| 场景 | 可行做法 | 必须保留的语义 |
| --- | --- | --- |
| `dialogState` 的 `pinned / muted / archived` | 三个现有 `Bool` 各占 4 B。若新增 `flags.n?true` 语法，三项共用一个 4 B 位图，可省 8 B | 每个字段只有开、关两态。新语法直接生成 bool，置位不再写入额外值 |
| `dialogPatch` 的同名字段 | 保留 `flags.n?Bool`，其中 n 对应存在位，字段出现后再读写 4 B 的 Bool | 省略表示不改，传 false 表示关闭，传 true 表示开启。`setMute.muted`、入群审批的 `accept` 同理 |

当前 RL 的 `flags:#` 记录可选字段是否出现，`flags.n?true` 尚未实现。若以后引入状态位，需与存在位统一检查 0–31 的位号、冲突与未知位。例如 `dialogState` 可分配 0、1、2 位表示置顶、静音、归档。置顶与归档为真时，位图为 `05 00 00 00`。只为一个普通布尔值新增 4 B 位图并不省空间。

### 其他候选项与保留项

- **字符串与字节串**　现行短长度头占 1 B，长度从 254 起用 `FE` 加 3 B 小端长度，尾部补 0–3 B。先统计短文本、中文、表情和附件描述的补零占比。若值得，再以独立编码做无填充对照，仍按 UTF-8 字节计长。不要顺带改变第一轮的字符串逻辑。
- **省略构造器 ID**　仅在声明能唯一确定具体构造器和布局时评估。`box<T>` 只改变 Rust 堆分配。像 [SyncEventUpdate](../Protocol/ripple/v1/sync.rl) 这样有多个分支的类型仍需判别信息。未知分支没有独立长度，不能靠猜测跳过。若业务要求可跳过，另行设计长度边界及跳过后的同步语义。
- **短编号**　保留规范化签名生成的 32 位 CRC32。高位分散的 ID 直接改成 Varint 可能变成 5 B。短编号方案需要稳定映射、冲突检查、永久禁止复用和版本协商，优先级低。
- **内存分配**　[列表解码](../Language/runtime/src/lib.rs)已按元素数预留空间，[编码器](../Language/runtime/src/encoder.rs)初始容量受写入上限与 128 B 中较小者限制。若实测存在反复扩容，再按常见帧长评估预留策略，避免对每帧预分配 1 MiB。

## 5. 建议实施顺序与验收

### 第一轮只做独立样例

1. **编译器**　在 [AST](../Language/compiler/src/ast.rs) 区分 Rust 值类型和编码方式。[解析器](../Language/compiler/src/parser.rs)保留 `varuint` 在规范化签名中的拼写，[检查器](../Language/compiler/src/checker.rs)的 `same_field` 比较编码方式。首轮未支持的组合（例如 `Vector<varuint>`）应明确报错，不能退回定长。
2. **生成与运行**　在[生成器](../Language/compiler/src/generator.rs)按字段选择专用读写函数，并把编码方式导出到 JSON 描述。运行库在 [Encoder](../Language/runtime/src/encoder.rs) 和 [Decoder](../Language/runtime/src/decoder.rs) 中沿用受限写入与读取。保留 [Wire for u32 / u64](../Language/runtime/src/values.rs) 的定长行为，否则普通数值、构造器和本地记录都会受影响。
3. **独立验证**　在[编译器测试](../Language/compiler/tests/compiler.rs)中使用第 2 节样例，配合[运行库测试](../Language/runtime/tests/records.rs)和 [Python 独立编解码](../Protocol/tests/rl_codec.py)按同一组字节互验。先验证旧布局不变，再比较候选布局。不要手改生成的 Rust 文件。
4. **决定是否接入**　对完全相同的合成数据分别编码、解码。只有在高频场景的完整帧有可复现收益，且耗时和分配成本可接受时，再决定是否进入正式协议。首轮不改业务声明、层号、数据库或现有客户端。

### 接入前的边界

- 目前连接通过 `invokeWithLayer` 绑定第 1 或第 2 层。同名声明的 `@since` 自动演进仅允许尾部追加字段。`uint → varuint` 会改变字节布局及默认构造器 ID，不能复用原 ID 或伪装成追加字段。若采用新布局，需要新构造器、明确的层选择和调用侧映射，检查嵌套的 `ChatMessage` 与 `ReceiptChanged`，不能向不识别它的层直接发送新分支。
- 三端共用 Rust 通信核心。同步核对[契约入口](../Protocol/ripple/v1/frame.rl)、[生成入口](../Protocol/rust/build.rs)、[协议测试](../Protocol/rust/tests/rl_contract.rs)、[独立协议检查](../Protocol/tests/check_protocol.py)与[持久化边界](Database.md)。按项目约定不额外设计旧客户端或历史数据迁移。
- 保留[外层帧](../Protocol/rust/src/codec.rs)的 4 B 大端长度和 1 MiB 正文上限，保留 Vector 的 ID、元素计数、分配预算和通用记录限制。紧凑编码后，同样长度的输入可能包含更多对象，需复查分配预算，不能仅为通过测试放宽限制。

### 可交付的验证结果

- [ ] 现有声明的 ID、字节序列和分层行为保持不变。样例的两种布局分别匹配第 2 节的 16 B 和 7 B，Rust 与 Python 能交叉解码。
- [ ] 覆盖每个 7 位边界的前后值、最大值、溢出、非最短编码、逐字节截断、非法 flags、非零填充和尾随数据。补充变长数后紧接整数、长度为 253 / 254 的字节串、中文或表情，以及非 4 B 倍数帧连续到达的用例。
- [ ] 按场景比较单条私聊、群消息、含 0 / 1 / 64 份汇总的历史页、会话列表和附件分片。记录样本量、字段出现次数、对象及完整帧字节数、编解码耗时 P50 / P95 和分配次数。固定机器、构建模式、数据与迭代次数，分别记录基线与候选。没有运行的数据留空。
- [ ] 结论逐字段写明采用或保留的原因。节省量按实际出现次数求和，时间与内存单独比较。若某字段节省很少却增加复杂度，保留定长也是有效结论。

**下一步**　先把原版和 `receiptSummaryCompact` 的两组字节写成独立测试向量，验证 `varuint` 的编解码。位图、无填充字符串和省略构造器分别评估，保证每次比较只改变一个因素。
