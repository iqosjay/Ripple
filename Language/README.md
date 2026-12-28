# Ripple Language

RL 把一行声明编译成带 32 位构造器 ID 的对象。编译时决定每个结果类型能接收哪些构造器、如何读写字段，以及函数应该返回什么。客户端和服务端都不需要在运行时加载协议文件。

## 从一个例子开始

[示例](examples/user.rl)允许用两种构造器创建 `User`。查到用户时返回 `user`，未查到时返回 `noUser`。`getUser` 接收一个整数，调用方总是按 `User` 解码。

```text
user id:int first_name:string last_name:string = User;
noUser id:int = User;

---functions---

getUser int = User;
```

在 Windows 仓库根目录执行以下命令。生成文件只放在构建目录内。

```powershell
cargo build --locked -p rl-compiler
.\target\debug\rlc.exe ids Language/examples/user.rl
.\target\debug\rlc.exe compile Language/examples/user.rl -o target/user.rs
.\target\debug\rlc.exe check Protocol/ripple/v1/frame.rl
.\target\debug\rlc.exe compile Protocol/ripple/v1 --target json -o target/ripple.json
```

`ids` 读取原文件，打印每个构造器和函数的 ID 与起始层。`compile` 默认生成 Rust，`--target json` 输出供检查工具使用的结构描述。以上命令不会改写源文件。`Protocol/rust/build.rs` 直接调用同一编译器库生成 Cargo 的 `OUT_DIR/ripple.v1.rs`。

### ID 从哪里来

遵循 [TL 官方的标识符规则](https://core.telegram.org/mtproto/TL)，默认计算完整规范化声明的 CRC32。RL 忽略注释、分号、层标注和显式 ID，将参数间的空白合并成单个空格。字段名与冒号之间没有空格，等号前后各有一个空格。`Vector<T>` 按 `Vector T` 计算，`bytes` 使用 `string` 的二进制签名，内存布局标记 `box<T>` 不参与计算。可用 `#` 加八位十六进制显式指定 ID。Ripple 的声明均由编译器自动计算，跨模块重复 ID 会使构建失败。

| 参与计算的文本 | ID | 写入流的前四个字节 |
| --- | --- | --- |
| `user id:int first_name:string last_name:string = User` | `d23c81a3` | `a3 81 3c d2` |
| `noUser id:int = User` | `35a56d26` | `26 6d a5 35` |
| `getUser int = User` | `b0f732d5` | `d5 32 f7 b0` |

例如 `getUser(42)` 的函数体一共八字节，依次为 `d5 32 f7 b0 2a 00 00 00`。`User::read` 先读一个 ID，再进入匹配的 `read_params`。生成的 Rust 枚举有 `User::User(RlUser)` 和 `User::NoUser(RlNoUser)` 两个分支。遇到无效 ID 立即返回错误。

## 编写契约

- `module user;` 声明文件名对应的模块。`import common;` 引入同目录的 `common.rl`。单独使用的示例可省略模块声明。跨模块引用要直接导入。完整协议入口是 [frame.rl](../Protocol/ripple/v1/frame.rl)。
- 文件默认从类型区开始。`构造器 参数列表 = 结果类型;` 定义对象。共享结果类型的不同构造器组成 Rust 枚举。单个无名参数可直接作为枚举分支的内容，例如 `conversationPeer.userId int = ConversationPeer;`。
- `---functions---` 开始函数区，`---types---` 切回类型区。函数也有构造器 ID。编译器为函数生成参数对象、`Rpc` 实现和返回类型检查。多个函数可以共享结果类型。`fault Error;` 声明通用错误。事件与不同消息内容都使用普通构造器。
- `flags:#` 必须放在第一个位置。`bio:flags.2?string` 表示只在第 2 位为 1 时读写个签。位号从 0 到 31，同一条声明内独立使用。未传、传空串、传 false 各有明确语义。
- `enum` 表示具名整数常量，首项为 0。`int`、`long`、`uint`、`ulong` 为 32 或 64 位定长整数。`Vector<T>` 是列表，`box<T>` 只控制 Rust 堆分配。类型图必须无环，最深 32 层。

## 二进制布局

参考 [Telegram 二进制序列化说明](https://core.telegram.org/mtproto/serialize)。RL 在 Ripple 自己的 TLS 连接中使用，外层边界见[通信协议](../Docs/Protocol.md#数据帧)。

| 值 | 编码 |
| --- | --- |
| 对象或函数 | 小端 u32 构造器 ID，随后是按声明顺序出现的字段。嵌套对象也带自己的 ID |
| 整数、枚举、flags | 小端，枚举和 flags 各占 4 字节 |
| Bool | true 为 `997275b5`，false 为 `bc799737` |
| bytes、UTF-8 string | 长度 0 到 253 用一字节。更长时用 `fe` 和三字节小端长度。随后写内容并补零到 4 字节边界 |
| Vector | `1cb5c415`，小端 u32 元素个数，逐个写入元素 |

单条网络正文最多 1 MiB，通用记录最多 64 MiB，单个字节串最多 16,777,215 字节，列表最多 262,144 项。读端在分配前检查剩余预算，拒绝未知构造器、未声明的 flags 位、无效 UTF-8、非规范长度、非零填充和尾随字节。网络接收端按帧处理错误，不在流中猜测下一个 ID。

## 分层与存储

[Telegram 的分层机制](https://core.telegram.org/api/invoking)将客户端支持的层与初始化关联。Ripple 将层号绑定到当前 TLS 连接。每次连接或重连只在首个 `invokeWithLayer` 中发送层号和 `hello`。服务端成功后固定该连接的层，后续 RPC 和推送复用它。不同连接可以同时使用不同层。新连接必须重新初始化。当前支持 1 和 2。

[common.rl](../Protocol/ripple/v1/common.rl) 声明当前层。[user.rl](../Protocol/ripple/v1/user.rl) 同时保留两套真实签名。`@since(2)` 为 `user` 增加个签，也为 `updateProfile` 增加可选个签。新读端可解码旧构造器，缺少的字段使用 Rust 默认值。旧客户端更新昵称时不传个签，服务端保留原值。写入数据库始终使用当前布局，按连接分层仅影响网络。

| 声明 | 第 1 层 | 第 2 层 |
| --- | --- | --- |
| user | `691d074d` | `b9ea4cbe` |
| updateProfile | `cf20f0f2` | `e26bb486` |

同名声明的自动升级目前只支持尾部追加字段。重排、改类型或移除字段需要新构造器和明确的业务处理。新增分支要确保旧层不会收到它。完整的历史版本自动转换超出当前实现范围。分层只覆盖 RL。此前 Protobuf 版本的客户端、缓存、会话和数据库记录需要一起更换，见[存储边界](../Docs/Database.md)。

## 验证

以下联调在 Windows 使用 MySQL 8.4 的可执行文件、OpenSSL 和本地模拟邮件。将最后一条命令中的 MySQL 目录替换为本机安装路径。各套件单独启动临时回环数据库，校验数据目录后初始化，退出时清理。部分套件会通过 Cargo 运行选用的集成测试。

```powershell
cargo build --locked --workspace --features ripple-android/host-sqlite
cargo test --locked --workspace --features ripple-android/host-sqlite
python.exe -B Protocol/tests/check_protocol.py
python.exe -B tools/check_rl.py --mysql-bin 'C:\Program Files\MySQL\MySQL Server 8.4\bin'
```

Android 宿主 SQLite 测试需要先[恢复源码](../Client_Android/lib_core/README.md#原生依赖快速恢复)。[独立 Python 编解码](../Protocol/tests/rl_codec.py)根据编译器导出的描述检查所有 RPC，并与真实 Rust 服务端互通。测试还核对标准 ID、旧层读取、跨层资料修改、非法输入和逐字节截断。
