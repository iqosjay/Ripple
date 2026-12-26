# 涟音 · Ripple

涟音是可自建服务的即时通信应用。Android 与 Windows CLI 共用 Rust 服务端，支持邮箱注册、密码登录、好友申请、私聊、逐条已读和群文字消息。Android 支持昵称与头像编辑、语音和圆形视频录制、表情输入以及恢复阅读位置。

两个客户端默认连接正式服务，内置公开 CA。验证码只用于注册。已登录设备会在下次启动时尝试恢复会话。

**接手开发请先读 [开发交接](Docs/Handoff.md) 和 [工程约定](AGENTS.md)。**

Windows x64 首次打开 Android 工程前，在仓库根目录运行以下命令恢复 [四种 Android 架构的原生依赖](Client_Android/lib_core/README.md#原生依赖快速恢复)。仅安装过 ARM64 依赖的开发机也需再执行一次。默认 APK 包含 armeabi-v7a、arm64-v8a、x86 和 x86_64。

```powershell
powershell.exe -NoProfile -File .\Client_Android\tools\restore_native_deps.ps1
```

## 开始使用

[Builds/Android/Ripple.apk](Builds/Android/Ripple.apk) 可直接安装。[Builds/Windows](Builds/Windows/) 提供 `ripple-cli.exe`、`ripple-email.exe` 和 `ripple-server.exe`。克隆后若看到的是 LFS 指针文件，安装 [Git LFS](https://git-lfs.com/) 并执行 `git lfs pull --include="Builds/**"`。自建服务需另外配置数据库、TLS 和发信服务。

- **Android**　首次打开可注册或登录。点侧栏头像编辑资料。点会话进入聊天，点顶栏头像查看对方或群资料。连接断开时点顶栏重试。
- **Windows**　解压独立邮箱版后运行 `Ripple.exe`。从源码构建后也可运行 [launch_client_email.cmd](launch_client_email.cmd)。按 R 注册，F3 选联系人，Enter 开始聊天，F1 查看快捷键。
- **跨端联调**　使用两个邮箱账号。根据对方 ID 申请好友，对方通过后打开私聊。停留在列表观察未读，打开会话核对逐条已读。手机可选图或按住录音，电脑可用 Ctrl+O 选附件、F6 预览。
- **自建服务**　按[连接与运行](Docs/Connection.md)准备 MySQL、TLS 和发信配置，再使用 [launch_server.cmd](launch_server.cmd)。[部署记录](Docs/Deployment.md)列出当前端口及停用的旧服务。

## 产品目标

- 邮箱验证码注册，邮箱和密码登录。Android 与 Windows CLI 可同时在线。
- 私聊和群聊支持文本、Unicode 表情、@ 提及、图片、语音消息和文件。音视频通话首版面向两人。
- 消息由服务器可靠保存。设备离线期间的消息将在上线后同步，新设备可恢复账号有权查看的历史。
- 每条消息区分已发送、已送达和已读。群消息作者可查看该条消息的已读人数和名单。
- 默认删除只影响自己的服务器副本和各台设备。私聊作者可以为双方撤回自己的消息。撤回不清除已经另存的文件或截图。传输加密与本地加密不等于端到端加密。

## 工程入口

| 目录 | 职责 |
| --- | --- |
| [Protocol](Protocol/) | Protobuf v1 契约、Rust 共享帧编解码、TLS 和静态检查 |
| [Server](Server/) | Rust/Tokio 服务端、连接测试和 MySQL 8.4 私聊存储 |
| [Client_Android](Client_Android/) | Android 7.0 起，Material Design 2、MVP、Kotlin 布局和 C++17 核心 |
| [Client_CLI](Client_CLI/) | Rust 命令行客户端，提供 `probe` 连接检查、`login` 邮箱账号和 `ripple-email` 独立分发入口 |
| [Client_Windows](Client_Windows/) | 预留 Windows 桌面客户端目录，仅含 `.gitkeep` |
| [Builds](Builds/) | Git LFS 托管的四架构 Android Release APK 和 Windows 版 CLI、服务端程序 |
| [Docs](Docs/) | 交接、设计、验收和已确认的产品决策 |

[架构](Docs/Architecture.md) · [通信协议](Docs/Protocol.md) · [消息语义](Docs/Message.md) · [同步](Docs/Synchronization.md) · [安全](Docs/Security.md) · [数据库](Docs/Database.md) · [Android](Docs/Android.md)

## 设计参考与致谢

感谢 [pinealctx/nexus-proto](https://github.com/pinealctx/nexus-proto) 提供的协议设计参考，尤其是用两个用户 ID 确定性生成私聊会话 ID 的方法。Ripple 独立定义通信协议、逐条回执与同步逻辑。

Android 交互参考 [Reader](https://github.com/iqosjay/Reader)，扫码参考 [MFA](https://github.com/iqosjay/MFA)。聊天输入、长按消息操作和已读标记参考 [Telegram Android 的 ChatActivity](https://github.com/TelegramMessenger/Telegram-Android/blob/master/TMessagesProj/src/main/java/org/telegram/ui/ChatActivity.java)，内置其静态表情、Unicode 映射和适配后的解码器。来源、许可与公开分发前的注意事项见 [Android 离线表情](Docs/Emoji.md)。

## 开源许可

Copyright © 2026 Roy (iqosjay)

Ripple 自研代码按 [GNU General Public License v3.0](LICENSE)（SPDX `GPL-3.0-only`）发布。第三方组件及素材保留各自的许可和版权声明。

Android 工程包含 [Gradle Wrapper 9.5.0](https://github.com/gradle/gradle/tree/v9.5.0)，遵循 Apache-2.0。保留上游脚本中的声明和 Wrapper JAR 内的许可文本。

Android Debug 和 Release 共用 [Reader 的公开签名文件](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/signing/roy_pub.jks)。任何人都能用这个身份签名，请从可信来源获取安装包。详见 [签名说明](Docs/Android.md)。
