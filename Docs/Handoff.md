# 涟音 Ripple · 开发交接

**更新于 2026-12-23 · Windows 双账号演示与 Android 连接检查。** Windows 上已构建 Rust 服务端、CLI 和签名的 Android ARM64 Release APK。按 [启动说明](Connection.md) 可体验 Alice 与 Bob 的双向文字聊天。演示数据只保存在服务进程内，重启即清空。Android 目前只提供连接检查、语言设置和帮助，尚未上真机。

| 本次构建机上的文件 | 用法 |
| --- | --- |
| `dist/Ripple-0.1.0-Windows-x64.zip` | 解压到可写目录，先运行 `launch_server.cmd`，再运行两次 `launch_client.cmd`。本机已有解压版 `dist/Windows/` |
| `dist/Ripple-0.1.0-arm64-v8a-release.apk` | Android 7.0 及以上 ARM64 设备的连接检查版本 |
| `dist/Ripple-0.1.0-Android-deps-Windows-x64.zip` | 换机可选。解压到项目根目录的 `.local/`，得到 `.local/native-deps/`，随后按 [Android 构建步骤](Android.md) 配置环境 |
| `dist/SHA256SUMS.txt` | 上述三个文件的 SHA-256 摘要 |

## 新会话从这里开始

1. 读根目录 [AGENTS.md](../AGENTS.md)，核对本页和实际文件。当前用户指令优先。不同电脑上的绝对路径和 SDK 版本可能不同。
2. 确认本轮任务属于协议、服务端、Android 或 Windows CLI。先看下面对应的入口和验收条件，无需重做已确认的选型。
3. 开工前检查已有修改。每次任务有进展时及时更新本页，交付前写清已做、未做、验证范围、风险与下一步。只记录对下一位开发者有用的事实。

本工程自研代码注释统一使用英文，包括 Protobuf、SQL、脚本和行尾注释。文档用中文，界面按语言资源提供。文本为 UTF-8 无 BOM。用户未明确要求时不编译、不隐式触发编译、不提交 Git。

## 项目与边界

涟音是一个可自建服务的即时通信应用。首批客户端是原生 Android 和 Windows 命令行。服务端使用 Rust。Windows 桌面 GUI、iOS、macOS、Linux 和 Web 仅为预留目录，除非用户明确点名，否则不创建对应工程。

**最重要的需求变更**　服务器保存消息、附件、回执和同步事件。已经取消一小时投递期限、纯转发服务器、仅由原设备恢复历史三项旧设想。即使双方从未同时在线、旧手机损坏，新设备登录后仍应获取账号有权查看的全部未删除历史。

- 邮箱验证码登录，首次验证自动注册。一个账号可同时登录一台 Android 和一台 Windows CLI，新登录替换同平台旧会话。
- **静默登录是强制要求。** 已登录用户重启后直接进会话列表，禁止闪过登录页。后台先 `ResumeSession`，凭证明确被拒后才 `RefreshSession`。除从未登录外，仅用户主动退出，或服务端在刷新重试后仍明确拒绝鉴权，才进入登录页。断网、超时、TLS 失败和服务异常均保留主界面并重试。
- 扫码或手动添加联系人，接受申请后才能私聊和通话。群聊支持开放加入、申请审核、退出、解散及个人免打扰。仅可读取有效在群期间的消息。
- 消息包括文本、图片、语音、文件、系统事件和通话记录。Unicode 表情属于文本，@ 提及位置按 UTF-8 字节计。首版通话限一对一，使用 FFmpeg 和 Google WebRTC。
- 服务器落库算已发送，任一接收设备落库算已送达，实际看到某条消息才算已读。群消息仅作者能查该条消息的已读人数和名单。同步进度不能代替已读回执。
- 删除仅作用于本账号全部设备，离线端下次联网收敛。已删除内容不得从历史、事件重放或附件入口重新取回。其他用户的合法副本保留。
- 传输使用 TCP、TLS 1.3、AES-256-GCM、自研 RPC 与 Protobuf。4 字节大端长度只计算正文。服务端可以处理明文，尚未设计端到端加密。

## 当前工作区

| 方向 | 已经写入 | 仍需实现 |
| --- | --- | --- |
| 协议 | [13 份契约](../Protocol/ripple/v1/)，[Frame 与 41 对 RPC](../Protocol/ripple/v1/frame.proto)，[静态检查](../Protocol/tests/check_protocol.py)，[Rust 共享帧和 TLS](../Protocol/rust/src/lib.rs)，Rust 与 C++ 绑定均已生成 | Android 和 Rust 跨端联调 |
| 服务端 | [Tokio 服务入口](../Server/src/main.rs)、[Hello 与 Ping](../Server/src/rpc.rs)、[双账号演示](../Server/src/demo.rs)、[PostgreSQL 初始迁移](../Server/migrations/0001_ripple.sql)、[消息用例](../Server/tests/message_lifecycle.sql) | 邮件登录、正式会话、持久化、推送和文件服务。数据库尚未执行迁移 |
| Android | `app`、`lib_ktv`、`lib_common`、`lib_core` 四个模块，[连接页面](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/connection/ConnectionActivity.kt)、[C++ 探测](../Client_Android/lib_core/src/main/cpp/transport/probe.cpp)、[静默登录控制器](../Client_Android/lib_core/src/main/cpp/session/session_controller.cpp)、语言设置与帮助中心 | 真机联调、登录、凭证存储、会话主界面、消息与媒体 |
| Windows CLI | [Rust 命令行入口](../Client_Windows/src/main.rs)、[probe](../Client_Windows/src/probe.rs)、[demo](../Client_Windows/src/demo.rs) 支持登录、收发文本和退出 | 正式账号、静默恢复、持久化和同步 |

### 开发时查哪里

- [架构和联调顺序](Architecture.md) · [RPC 与帧格式](Protocol.md) · [消息和通话](Message.md) · [同步与删除](Synchronization.md)
- [登录、凭证和加密](Security.md) · [数据库事务边界](Database.md) · [Android 交互与参考代码](Android.md)
- Android 包名已确认 **`com.roy.android.ripple`**，最低 API 24。以 [Reader](https://github.com/iqosjay/Reader) 为准，使用 Material Design 2、VirtualActivity、MVP、纯 Kotlin 布局。主题、揭露动画、搜索及纵向 FAB 直接复用 Reader 的实现。扫码按 [MFA](https://github.com/iqosjay/MFA) 的 CameraX + ZXing。聊天布局与表情参考 Telegram，Material Design 2 优先。
- Android 的 `lib_core` 使用 C++17、非阻塞 TCP、epoll ET，所有原生依赖最终并入 `libripple.so`。SQLite 使用官方源码与 Reader 封装，AES-256-GCM 加密敏感字段。设置中可输入 IP 和端口，局域网调试无需 USB 转发。
- 仅参考 [nexus-proto](https://github.com/pinealctx/nexus-proto) 设计，保留 [README 致谢](../README.md)。不要复制该仓库代码、引入 gRPC 或改为会话级已读。私聊 ID 的高 32 位是较大用户 ID，低 32 位是较小用户 ID。

## 建议的下一个可验收步骤

先看 [局域网联调步骤](Connection.md)。运行 `launch_server.cmd`，将它打印的公开 CA 证书单独传给同一局域网内的 Android 真机。首屏输入服务端 IP 和端口（默认 7443），核对指纹，分别用正确和错误的 CA 验证 TLS、Hello、Ping。该流程不发验证码。演示模式以外的业务 RPC 仍返回 UNSUPPORTED_METHOD，不能据此清理会话。

开发可直接继续接入邮箱验证码与静默登录。首个账号场景是在局域网中登录一次，关闭应用、断网再启动仍直接显示会话列表，恢复网络后自动补齐数据。收到明确拒绝并静默续期失败才回登录页。

确定账号闭环后，再做两账号私聊、离线三天恢复、逐条跳读和本账号删除，最后接入群组、附件、通话及 CLI。上述顺序是开发建议，不改变用户之后指定的优先级。

## 检查记录

- 在工程根目录用 `py -3 -B Protocol/tests/check_protocol.py` 做静态检查，当前 126 个消息类型、13 个枚举和 41 对 RPC 通过。其他系统可用 `python3 -B`。该检查无需安装 Protobuf 工具链。
- 已核对工程文本的 UTF-8 无 BOM 编码、英文注释、本地文档链接、Android 包名及五种语言各 53 个资源键。帮助模型引用与 8 组问答一致。
- PostgreSQL 脚本仅做语法检查。独立解析器无法直接解析 `read_sync` 返回的自定义 schema 类型，检查该函数体时仅在内存中替换了返回类型的 schema。实际数据库行为仍须在独立测试库验证。
- Windows x64 上 `cargo build --release --locked`、格式、Clippy（警告视为错误）和 Release 测试均通过，15 项测试覆盖共享帧、CLI、服务端和演示逻辑。[本机联调脚本](../tools/check_demo.py) 在源码目录和解压包中均通过，覆盖 TLS、验证码输错重试、双账号登录、中文及表情收发和退出。另测 `probe` 正常往返及错误 CA 被拒。
- JBR 21 下 `:app:assembleRelease` 成功。APK 版本 0.1.0（1），minSdk 24，targetSdk 37。`apksigner` 验证 v2 签名通过，证书 SHA-256 与 Reader 一致。`zipalign` 的 16 KiB 检查通过。包内只有 `lib/arm64-v8a/libripple.so` 一个原生库，已检查 AArch64 架构、JNI 导出和系统动态依赖。未在设备上安装、运行或验证跨端互通。

## 跨机器协作

Git 远端为 `git@github.com:iqosjay/Ripple.git`，开发分支为 `dev`。自研代码采用 [GPL-3.0-only](../LICENSE)。公司电脑拉取分支后按 [Windows 构建与联调](Connection.md) 和 [Android 原生依赖准备](../Client_Android/lib_core/README.md) 复现。本轮 Windows 上已完成 OpenSSL、Protobuf 和 Abseil 的 Android 交叉编译，无需 Linux。FFmpeg 和 WebRTC 尚未接入，构建条件待验证。

`.local/`、`dist/`、`target/` 和 Gradle 构建产物均不随 Git 同步。iOS、Linux、macOS、Web 四个预留目录仅放 `.gitkeep`。新电脑首次运行服务端会生成独立 CA，客户端需重新导入。Android Release 按项目所有者要求使用 Reader 已公开的 `roy_pub.jks` 及其公开 Gradle 配置，任何人均可使用该身份签名。不得将其用于服务端 TLS 或证明发布者身份。私人环境、验证码、会话凭证及本地 TLS 私钥均不入库。
