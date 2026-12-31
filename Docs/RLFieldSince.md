# Ripple RL · 从 Layer 1 到第一次字段升级

2026-12-29 · 新系统设计提案 · 配套 [服务端伪代码与验收用例](RLServerLayers.md)

> 本文以徽章说明字段演进，属于示例。当前 Layer 1 基线包含[私聊动态](Protocol.md#私聊动态)，没有为 `User` 增加徽章字段。

**起点是 Layer 1，`User.gender` 从第一天就支持自由填写。** 服务端和数据库按新系统设计。开发者维护 RL 声明，`rlc` 生成 Rust 模型、编解码器和方法映射。即使字段级 `@since` 延后，完整 RL 声明也能走全自动生成路径。

## 1. 先定第一版，再演示第一次升级

### 第一版只定义当前需要的布局

在 [common.rl](../Protocol/ripple/v1/common.rl) 声明一次 `layer 1;`。每个构造器或函数只定义一份完整字段表。第一版直接使用选定的编码，包含 `varuint` 或 `flags.n?true` 的字段也直接写进基础布局。无需为这些字段添加版本注解。

下面是 [user.rl](../Protocol/ripple/v1/user.rl) 的两个分区节选。`FileInfo` 与 `UpdateProfileResponse` 引用所在模块及其导入提供的类型。实际文件保留模块声明、导入和其他类型。代码中的性别是单行文本，没有固定选项。

```rl
user flags:#
  user_id:int
  nickname:string
  avatar_file_id:bytes
  revision:long
  avatar:flags.0?FileInfo
  bio:string
  gender:string
= User;

---functions---

updateProfile flags:#
  operation_id:bytes
  nickname:flags.0?string
  avatar_file_id:flags.1?bytes
  bio:flags.2?string
  gender:flags.3?string
= UpdateProfileResponse;
```

| 用户意图 | `updateProfile.gender` | bit 3 | 成功后的 `User.gender` |
| --- | --- | --- | --- |
| 只改昵称等其他资料 | `None` | 0 | 保持原值 |
| 主动清空 | `Some("")` | 1 | `""`，未设置 |
| 填写自述 | `Some("自定义")` | 1 | `"自定义"` |
| 提交超长或多行文本 | 例如 `Some("A\nB")` | 1 | 整个补丁返回 `InvalidArgument`，不部分写入 |

- **显示范围。** `User` 是公开资料。账号初始值为 `""`，注册无须填写。自己看到本地化的“未设置”，其他人不显示空值。填写时提示与个人资料相同的可见范围，按接收者的读取权限下发，不主动推断或翻译用户填写的内容。
- **线上类型。** 快照 `gender:string` 对应 Rust `String`，始终编码，空串占 4 字节。补丁 `gender:flags.3?string` 对应 `Option<String>`，未传复用已有的 flags，不额外占字节。只修改性别属于有效操作，四项全缺省才是空补丁。`bio` 继续使用 bit 2。
- **建议的输入规则。** 自由填写单行文本。建议定义共享的 `valid_gender`，原始文本最多 32 个 Unicode 标量值。拒绝 Unicode 控制字符、U+061C、U+200E–200F、U+2028–202E 和 U+2066–206F。无效 UTF-8 在解码阶段拒绝。用原始补丁算摘要，通过校验后按 Rust `str::trim` 去掉首尾空白再入库。纯空格等效清空，内部空格、大小写和原有 Unicode 序列保留。32 是提议的显示与输入上限，不影响 RL 类型。

### 将来怎样加一个字段

假设未来要给公开资料增加可选徽章，且还要支持这一版客户端。只在那时把上限改成 2，开放 `1..=2`。下面的 `badge` 仅作演示，性别在两个布局中都存在。

```rl
user flags:# user_id:int nickname:string avatar_file_id:bytes revision:long
  avatar:flags.0?FileInfo bio:string gender:string
  @since(2) badge:flags.1?string
= User;
```

| 写给谁 | 构造器 ID | 可用位 | 没有头像时的例子 |
| --- | --- | --- | --- |
| Layer 1 | `fd531b53` | 0 | 即使内存中有徽章，也写 `flags=0`，在 `gender` 结束 |
| 将来的 Layer 2，无徽章 | `dd965b2e` | 0、1 | 写 `flags=0`，没有徽章字节 |
| 将来的 Layer 2，徽章 `"A"` | `dd965b2e` | 0、1 | 写 `flags=2`，在 `gender` 后追加 `01 41 00 00` |

`@since` 决定布局中是否定义字段，flags 决定本次是否传值。即使没有传徽章，写给第 2 层仍使用第 2 层 ID。新读端按第 1 层 ID 解码时把徽章补为 `None`。头像位不变，嵌套对象使用原连接层。

**不依赖新语法的实现。** 下列展开式使用已有语法，所在模块集要声明 `layer 2;`。字段标注暂缓时，仍由编译器生成两个布局和同一个 `User`。这两套表示二选一。

```rl
user flags:# user_id:int nickname:string avatar_file_id:bytes revision:long
  avatar:flags.0?FileInfo bio:string gender:string
= User;
@since(2) user flags:# user_id:int nickname:string avatar_file_id:bytes revision:long
  avatar:flags.0?FileInfo bio:string gender:string badge:flags.1?string
= User;
```

## 2. 字段级 @since 的语法与编译期约束

本节及第 3 节说明字段级标注的设计。编译器支持的写法及限制见[语言说明](../Language/README.md)。

沿用 RL 的十进制层号、类型、注释和换行规则。`D` 为本条声明的起始层，默认 1。`L` 为当前 schema 的最高层，由 `layer` 声明确定，省略时为 1。

```text
declaration  := [ "@since(" D ")" ] name [ "flags:#" ] member* "=" result ";"
member       := [ "@since(" N ")" ] fieldName ":" fieldType
```

这里只列字段简写涉及的产生式。显式 ID、无名参数、声明级 `@since` 和 `@recode` 语法仍可独立使用。

1. 标注只修饰紧跟的**一个具名字段**，用于对象构造器或函数输入。允许声明以 `@since(D)` 开始。无标注字段从 D 起生效，显式 N 满足 `D ≤ N ≤ L`，同 D 的标注等效于省略。每个字段至多标注一次。
2. 字段有效起始层必须按源码顺序非递减。两个字段同时在层 2 引入，两个都写 `@since(2)`。在它们后面写一个未标注字段会回到 D，D 小于 2 时编译失败。这样能保证旧布局总是新布局的前缀（flags 头单独处理）。禁止自动重排。
3. 首版只给全具名、自动计算 ID 的声明提供简写。字段上禁止 `@recode`，也不能修饰 `flags:#`、枚举项、返回类型或无名参数。带 `#xxxxxxxx`、含无名参数或声明头为 `@recode` 的单条声明不能使用字段标注。手工指定历史 ID 时保留逐层完整声明。
4. 以同名、同种类、同结果的声明为一组。每条声明覆盖从 D 到最后一个字段起始层的变更点，其余完整声明按起始层排序，区间不能相交。允许简写后接更晚的完整 `@recode(n)` 或 `@since(n)`。新声明须从上一个最终布局继续，不能重新引入旧前缀。相同结果类型的不同构造器各自演进。
5. `@since` 仅支持追加。只改编码时用现有 [`@recode`](RLEncoding.md)，例如 `uint → varuint`。同一层既重编码又加字段、改名、重排、删字段、改类型或改原位号，均不能用本简写表达。应拆分变更或新设构造器并审查降级语义。不得静默覆盖历史 ID。
6. 复用现有 `flags:#` 位置、唯一性和位号校验。`flags.n?true` 占位且不带值，`flags.n?Bool` 表示可缺省的布尔值，置位时还要读取 Bool。两者共享位号 0–31。没有任何标记字段时单独写 `flags:#` 仍报错。
7. 第一版允许追加可选字段、状态位、列表，以及缺省值有业务含义的必填标量或枚举。缺省值分别为 `None`、`false`、空列表、标量零值或枚举值 0。字符串与字节串的零值为空。追加的单个对象或联合类型必须可选，含 `box<T>`。基础布局中的必填对象不受这条“追加”限制。无法区分“未提供”和“清空”时使用可选值。低层无法表达新写入意图时，客户端明确阻止提交。
8. 必须递归检查从该层可达的字段和函数返回类型。运行时若值选中了更高层才支持的具体分支，发送端仍要按[服务端方案](RLServerLayers.md)处理。

### 首个可选字段出现时如何写 flags

下面是独立的教学文件，勿合入生产 `user.rl`。它保留讨论中的 Layer 6 示例。第 1 节中的头像字段是基础布局的一部分。

```rl
layer 6;
user flags:#
  id:long
  first_name:string
  last_name:string
  @since(2) username:flags.0?string
  @since(6) avatar:flags.1?string
= User;
```

| 连接层 | 选择的 ID | ID 后的布局 | 可用位 |
| --- | --- | --- | --- |
| 1 | `fbb535b6` | `id, first_name, last_name` | 没有 flags 字 |
| 2–5 | `efc3ab90` | `flags, id, first_name, last_name, [username]` | bit 0 |
| 6 | `d1f2dcf5` | `flags, id, first_name, last_name, [username], [avatar]` | bit 0、1 |

中括号表示条件出现。`flags:#` 是否属于签名和字节流，由该布局是否**定义了**至少一个标记字段决定。第 1 层不写 flags，第 2 层未传用户名时仍写 4 字节零，第 6 层只有头像时写 `02 00 00 00`。第 5 层即使内存中有头像也不能置 bit 1。若错误地给第 1 层多写 4 个零，后面的 `long` 就会读错。

## 3. rlc 实现路径

最小切入点在 [parser.rs](../Language/compiler/src/parser.rs) 的 `declaration` 和 [lib.rs](../Language/compiler/src/lib.rs) 的 `Program::finish`。目前 parser 立即拼接完整签名并算一次 ID，`Member` 里已经丢失部分源拼写。切勿从生成的 Rust 类型反推签名。

| 步骤 | 位置 | 输出或约束 |
| --- | --- | --- |
| 解析 | [lexer](../Language/compiler/src/lexer.rs)、[parser](../Language/compiler/src/parser.rs) | 词法已支持 `@`。在判断是否具名之前识别字段标注，记录标注位置、有效起始层、规范签名片段和原 `Member`。保留声明头、flags 位置和显式 ID 信息 |
| 展开 | [ast](../Language/compiler/src/ast.rs)、`Program::finish` | 用临时声明保存以上信息。全部模块加载后确定 L，检查区间，在原位置按变更点升序生成普通 `Declaration / Layout`，保留文件、行列和模块归属 |
| 语义检查 | [checker](../Language/compiler/src/checker.rs) 的 `lower / layouts` | 沿用重复名、位号、ID 冲突、类型、模块导入、循环、深度和追加前缀规则。检查展开后的每个 ID，包括不会用于当前层写入的 ID |
| 生成 | [generator](../Language/compiler/src/generator.rs) 的 `record / choice / rpc / schema` | 复用现有 Rust、JSON、ID 输出和 [build.rs](../Protocol/rust/build.rs)。简写合并后不增加 Rust 版本类、不增加业务 RPC、不引入运行时 schema 查找 |

展开伪代码，变量代表编译期数据结构。

```text
validate_field_starts_and_source_intervals_before_expansion()
for declaration in stable_source_order:
  D = declaration.since_or_1
  points = sorted_unique([D] + starts_of_annotated_fields)
  for n in points:
    fields = prefix_with_start_at_most(n)
    has_flags = any(field.ty.flagged() for field in fields)
    parts = [declaration.name]
    if has_flags:
      parts.append("flags:#")
    parts.extend(field.canonical_part for field in fields)
    signature = join_with_single_space(parts) + " = " + declaration.result
    id = explicit_id_if_legal_else_crc32_utf8(signature)
    emit_declaration_at_source_position(n, fields, signature, id, declaration.metadata)
check_existing_schema_rules()
check_appended_defaults_for_all_layouts()
check_all_types_calls_and_fault_at_change_points()
```

- 有几个不同变更点就生成几个布局。D 层没有可见字段时保留零字段构造器。原有无简写的声明保留原 `recode` 标记和显式 ID。按源码位置替换，避免模块加载顺序影响 `ids`。
- `canonical_part` 复用现有拼写规则，`bytes` 按 `string` 计，`box<T>` 不进入签名，`Vector<T>` 写作 `Vector T`。保留 `varuint`、`flags.2?string` 等编码信息。注解、分号和注释都不进签名。最终写入小端 32 位 ID。
- `types.*.members` 描述当前内存对象，`layouts[].members` 分别描述实际布局。写端选择起始层不超过连接层的最新布局，只用该布局成员计算 flags。读端按收到的 ID 分派，拒绝超过连接层的 ID、未知位和尾随字节。高层允许读取已有低层 ID，缺字段按 Rust 默认值补齐。成员嵌套时继续使用**连接层**，不能把父布局起始层传给子对象。
- 函数同样展开。`Request` 按输入构造器接受可用的历史 ID，`Method` 和 `request_method` 维持当前逻辑方法标识，禁止把旧包头直接交给只认识最新 ID 的 `Method::try_from`。仍须检查响应类型。
- 位置诊断沿用现有错误分类。层号越界、次序倒退、声明区间相交归 `RL0016`，非法 flags 归 `RL0017`，重复位或 ID 冲突归 `RL0021`。新增诊断应指出声明名、冲突层和字段位置。合成布局的错误要能追到触发该变更的标注。

### 交叉评审补充的检查

**先检查声明区间，再展开。** 每条原始声明记录 `[D, max(D, 字段起始层...)]`，包括没有字段标注的单点区间。只对包含字段简写的同名组做新检查。按 D 排序的是区间副本，后一个起点不大于之前的最大终点即冲突。不允许先把字段展平再依赖 `checker::layouts`。

```text
layer 3;
x id:int @since(3) a:int @since(3) b:int = X;
@since(2) x id:int a:int = X;
```

这里 `[1,3]` 和 `[2,2]` 相交，第二条把 `a` 偷提前了一层。直接展开排序却得到 `id → id,a → id,a,b`，旧前缀检查会放行。应在展开前报 `RL0016`，标出两条声明和字段 `a` 的位置。

**递归检查可用层。** 仅检查直接引用会漏掉下面的 `Root → Middle → Late`。第 1 层不能写出必填的 `Late`，必须报错并给出完整路径。

```text
layer 3;
root child:Middle @since(3) title:string = Root;
middle child:Late = Middle;
@since(2) late id:int = Late;
```

在现有符号解析、模块校验、无环和深度检查后，对整套协议做以下检查。无论维护完整声明还是使用简写，都要覆盖未标注的引用方。保留展开前的声明位置索引，遍历原始构造器及其布局，勿只查看最新 Rust 成员或全局 `Request / Response` 枚举。

1. 检查点取 schema 内所有声明和字段的变更层去重值（含第 1 层）。无需逐个遍历 31 位层号空间。每个检查点只检查已到起始层的声明，对每个构造器选该层可写的最新布局。
2. 对该布局的字段递归剥离 `flags.n?`、`Vector` 和 `box`。标量、枚举直接可用。对象类型在该层至少有一个可选构造器，且每个当层已开放的构造器都应能解析其引用链。后续层才出现的分支不计入本层。函数还需从它自己的返回类型开始遍历。
3. 首版保守处理可空和空列表，不允许靠“恰好没值”绕过不可用的类型。以 `(类型, 检查层)` 缓存结果，错误保留从根到失败字段的路径。跨模块也遵守此规则。显式写法和简写使用同一套展开后校验规则。
4. 每个已开启的 RPC 都从其输入、返回类型和公共错误类型 `fault` 分别检查。对编译器合成的 `Request / Response` 只考虑该层可调的方法和可返回的分支。业务记录必须检查所有可用分支。不能因为某处已经有一个能生成的结果，就忽略其他 RPC 的失败路径。

例如以下 `fetch` 没有标注，默认在第 1 层开放，而唯一的返回构造器直到第 2 层才出现。需诊断 `fetch → Late`。将 `fetch` 也推迟到第 2 层，或提供第 1 层可用的返回布局才能通过。同样要测试普通外层字段及仅在高层出现的 `fault`。

```text
layer 3;
@since(2) late id:int @since(3) title:string = Late;
---functions---
fetch = Late;
```

**防止生成不可写的默认值。** 以下例子有能够在第 2 层写出的 `z`，所以仅做类型可用性检查仍然不够。

```text
layer 3;
z = Item;
@since(3) a = Item;
root @since(2) value:Item = Root;
```

第 1 层读出的 `Root` 没有 `value`。生成器会补 `Default::default()`，联合类型按名字排序后第一个是 `A`，直到第 3 层才能编码。这个对象一旦写回第 2 层就会失败。首版对所有追加布局拒绝新增的必填单个对象或联合字段，报 `RL0016`。可将上例改为 `root flags:# @since(2) value:flags.0?Item = Root;`，读到第 1 层时补 `None`。同一条限制适用于完整声明追加字段，不能通过改写语法绕过。运行时显式选择高层分支时，发送端仍需检查目标连接能否表达。

**保持声明顺序。** `lower` 在分组前依次把布局加入 `schema.ids`，这还决定 JSON 的 `constructors` 数组顺序。要验证简写与展开式等价时仅合并同文件、同一分区、相邻且按层递增的声明，忽略空行和注释。如果本来是 `x₁, y, x₂`，改写后就会变成 `x₁, x₂, y`。即便 CRC 集合相同也不能通过输出比对，须保留展开写法。禁止通过全局排序期望值来掩盖差异。

## 4. 可以逐字节核对的样例

这里的第 1 层均指**本提案的起点**。下面只列资料对象和补丁正文，不包含 RPC 外壳、帧头或长度前缀。

| 新构造器 | ID | 小端字节 | 合法 flags |
| --- | --- | --- | --- |
| `user` | `fd531b53` | `53 1b 53 fd` | `0x01` |
| `updateProfile` | `2130ed9e` | `9e ed 30 21` | `0x0f` |

**公开资料**　仅用于编解码的样例取 `user_id=56`、昵称 `"Kai"`、空头像 ID、`revision=1`、无头像描述、个签 `"Hi"`、性别 `"女"`。资料正文 36 字节。第 2 行只用于将来的徽章测试，长度 40 字节。

```text
L1    531b53fd 00000000 38000000 034b6169 00000000 0100000000000000 02486900 03e5a5b3
L2+A  2e5b96dd 02000000 38000000 034b6169 00000000 0100000000000000 02486900 03e5a5b3 01410000
```

**资料补丁**　下表用 P 代指同一段编码后的操作 ID。它由长度 `10`、16 字节值和 3 个填充零组成。各行是独立编解码样例。在业务测试中给不同操作分配不同 ID。

```text
P = 10 000102030405460788090a0b0c0d0e0f 000000
```

| 意图 | 请求正文 | 字节数 |
| --- | --- | --- |
| 只改昵称 | `9eed3021 01000000 P 034b6169` | 32 |
| 清空性别 | `9eed3021 08000000 P 00000000` | 32 |
| 将性别设为 `"女"` | `9eed3021 08000000 P 03e5a5b3` | 32 |
| 清空个签，同时把性别设为 `"女"` | `9eed3021 0c000000 P 00000000 03e5a5b3` | 36 |

把第 2 行 bit 3 清掉并保留末尾 4 字节，会产生尾随字节。置 bit 3 却删掉最后 4 字节，会导致截断。置 bit 4 会超出当前掩码。这些情况均应在解码阶段拒绝。`03 e5 a5 b3` 的首字节是 UTF-8 字节数。字符串 `"自定义"` 有 3 个标量值，编码为 `09 e887aae5ae9ae4b989 0000`，整体 12 字节。合法字符串中有换行符时，应在业务校验中拒绝。

### 只用于编译器测试的两个独立例子

**追加再重编码**　独立样例先加一个可选项，再只改变计数的写法。原始 `counted` 产生第 1、2 层，第三层仍用完整声明。两者之间无需额外的桥接类。

```text
layer 3;
counted flags:# count:uint @since(2) note:flags.0?string = Counted;
@recode(3) counted flags:# count:varuint note:flags.0?string = Counted;
```

取 `count=56` 且未传 note。按下表逐字节比较，顺带验证首次引入 flags 和第 3 层不把末尾 varuint 补齐。

| 层 | ID | 完整对象 | 长度 |
| --- | --- | --- | --- |
| 1 | `1df909ee` | `ee09f91d 38000000` | 8 B |
| 2 | `2de96894` | `9468e92d 00000000 38000000` | 12 B |
| 3 | `f38f4438` | `38448ff3 00000000 38` | 9 B |

**ID 相同也要拒绝的改动**　在两个独立文件版本中分别写 `sample note:bytes = Sample;` 和 `sample note:string = Sample;`。二者的 ID 都是 `f2c105af`，但 `af05c1f2 01ff0000` 只有前者能读，`ff` 无法单独表示 UTF-8 字符。将 `@since(2)` 误改为 `@since(3)` 也能保留 ID 集合却丢失第 2 层的布局。比较基线时必须连同层号、字段原类型、位号和顺序一起核对。

## 5. 实施与验收

### 先验证一套完整 Layer 1

1. 用完整 RL 声明确认生成的 `User.gender` 是 `String`，`UpdateProfileRequest.gender` 是 `Option<String>`。检查 ID、字段顺序、flags、方法映射和第 4 节的字节。所有端使用同一份契约。
2. 按[服务端清单](RLServerLayers.md)跑通新建账号、填写、修改、清空、重试、多端刷新和重连。首版只验收新 Layer 1。
3. 将这套新契约作为第一次发布的参照，保留规范签名与原始类型、位号、层号和样例字节。将来的升级测试从这里开始。

### 有多层需求时再启用简写

| 步骤 | 验收条件 |
| --- | --- |
| A 独立对照 | 在[编译器测试](../Language/compiler/tests/compiler.rs)里手写等价的两套 RL 输入。固定第 4 节样例和第 1 节徽章的 ID、字段、位号与字节。运行时编解码全部由编译器生成 |
| B 正例 | 相同模块、入口、顺序和逻辑布局下，展开式与简写式的 `Program::ids() / schema() / rust()` 逐字节一致。覆盖同层多字段、延迟起始、空前缀、首次 flags、bit 31、嵌套、联合、函数与再编码 |
| C 反例 | 越界、倒序、重复标注、重复位、非法目标、显式 ID 混用、区间重叠、传递依赖不可见、重复 ID 均应定位到源文件行列并拒绝 |
| D 有真实用途后试用 | 对首个实际跨层字段先验证完整声明，再替换为简写。复测收发双方、重试、存储和回退。无法证明等价时继续使用完整声明，禁止手改生成文件 |

这里的输出一致只比较**同一个新契约的两种写法**。业务方若确认需要 Layer 2，先在隔离测试中证明第 1 层的请求和响应仍符合已发布的定义，再开放双层服务。

**验证边界**　本提案独立复算示例签名，并用手工布局和 [Python 编解码器](../Protocol/tests/rl_codec.py) 核对固定字节。已覆盖资料补丁的 16 种位组合，包括结构可读但业务拒绝的全缺省补丁。提案评审阶段只验证了文档。后续实现见[编译器](../Language/README.md)、[分层回归](../Protocol/rust/tests/layers.rs)与[首版发布记录](Deployment.md)。
