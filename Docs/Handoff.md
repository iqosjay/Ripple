# 涟音 Ripple · 开发交接

**更新于 2026-12-23 · 当前阶段为 v1 协议、数据模型及客户端基础逻辑。** 当前工程没有可启动的应用、服务或演示账号。下文的产品行为是实现目标，完成度见「当前工作区」。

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
| 协议 | [13 份契约](../Protocol/ripple/v1/)，[Frame 与 41 对 RPC](../Protocol/ripple/v1/frame.proto)，[静态检查](../Protocol/tests/check_protocol.py) | 客户端和 Rust 代码生成接入、帧解析、TLS 与网络互通 |
| 服务端 | [PostgreSQL 初始迁移](../Server/migrations/0001_ripple.sql)，[消息生命周期用例](../Server/tests/message_lifecycle.sql) | Rust/Tokio 工程、鉴权、邮件、事务调用、在线推送及文件存储。数据库尚未执行迁移 |
| Android | [静默登录控制器](../Client_Android/lib_core/src/main/cpp/session/session_controller.cpp)、[控制器测试源码](../Client_Android/lib_core/src/test/cpp/session_controller_test.cpp)、[帮助模型](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/HelpCenter.kt) 和五种语言的 8 组问答 | Gradle、Manifest、原生构建、Java JNI、凭证存储、网络、真实页面、导航、设置与帮助入口 |
| Windows CLI | 已确定协议、会话与同步语义，目录预留 | 命令行程序尚未创建，开发语言未锁定 |

### 开发时查哪里

- [架构和联调顺序](Architecture.md) · [RPC 与帧格式](Protocol.md) · [消息和通话](Message.md) · [同步与删除](Synchronization.md)
- [登录、凭证和加密](Security.md) · [数据库事务边界](Database.md) · [Android 交互与参考代码](Android.md)
- Android 包名已确认 **`com.roy.android.ripple`**，最低 API 24。以 [Reader](https://github.com/iqosjay/Reader) 为准，使用 Material Design 2、VirtualActivity、MVP、纯 Kotlin 布局。主题、揭露动画、搜索及纵向 FAB 直接复用 Reader 的实现。扫码按 [MFA](https://github.com/iqosjay/MFA) 的 CameraX + ZXing。聊天布局与表情参考 Telegram，Material Design 2 优先。
- Android 的 `lib_core` 使用 C++17、非阻塞 TCP、epoll ET，所有原生依赖最终并入 `libripple.so`。SQLite 使用官方源码与 Reader 封装，AES-256-GCM 加密敏感字段。设置中可输入 IP 和端口，局域网调试无需 USB 转发。
- 仅参考 [nexus-proto](https://github.com/pinealctx/nexus-proto) 设计，保留 [README 致谢](../README.md)。不要复制该仓库代码、引入 gRPC 或改为会话级已读。私聊 ID 的高 32 位是较大用户 ID，低 32 位是较小用户 ID。

## 建议的下一个可验收步骤

如果用户未另行指定，优先完成最小连接流程。建立 Rust 服务端和 Android 原生核心的工程入口，先对照 [Ping 样例](Protocol.md) 接入四字节大端帧、TLS 和 Hello。随后接入邮箱验证码与静默登录。首个可用场景是在局域网中登录一次，关闭应用、断网再启动仍直接显示会话列表，恢复网络后自动补齐数据。收到明确拒绝并静默续期失败才回登录页。

确定账号闭环后，再做两账号私聊、离线三天恢复、逐条跳读和本账号删除，最后接入群组、附件、通话及 CLI。上述顺序是开发建议，不改变用户之后指定的优先级。

## 检查记录

- 在工程根目录用 `py -3 -B Protocol/tests/check_protocol.py` 做静态检查，当前 126 个消息类型、13 个枚举和 41 对 RPC 通过。其他系统可用 `python3 -B`。该检查无需安装 Protobuf 工具链。
- 已核对 36 个工程文本文件的 UTF-8 无 BOM 编码、英文注释、59 处本地文档链接、Android 包名及五种语言各 19 个资源键。帮助模型引用与 8 组问答一致。
- PostgreSQL 脚本仅做语法检查。独立解析器无法直接解析 `read_sync` 返回的自定义 schema 类型，检查该函数体时仅在内存中替换了返回类型的 schema。实际数据库行为仍须在独立测试库验证。
- 此轮只做源文件和静态检查。未执行 protoc、编译、数据库迁移、运行时测试、端到端联调或 Git 提交。测试源码存在不代表通过运行验证。

## 跨机器协作

Git 远端为 `git@github.com:iqosjay/Ripple.git`，开发分支为 `dev`。公司端获取该分支后从本页接手。自研代码采用 [GPL-3.0-only](../LICENSE)，第三方组件需跟踪各自的许可。未推送的本地文件不会自动出现在另一台电脑上。仓库中不放私人环境配置、实际验证码或签名密钥。
