# 涟音 · Ripple

涟音是一款可自建服务的即时通信应用。Android 和 Windows 命令行客户端都支持实时私聊、逐条已读、未读计数、删除、撤回和个人资料编辑。手机可按住录制语音和圆形视频，电脑可从本地发送图片、音频和 MP4，并将收到的附件另存为文件。

首次安装 Android 默认使用 Alice 和 Bob 的演示服务。在登录页点「使用邮箱登录」可切换至独立的邮箱服务，使用内置服务时无需手动导入证书。本机服务默认使用内存，重启后清空。启用 [MySQL 8.4 持久化](Docs/Database.md) 后，重新登录可取回仍有权访问的历史和附件。[邮箱注册、登录与会话恢复](Docs/Email.md) 使用独立服务端入口，Android 和云端两套服务均已支持[开放群聊](Docs/Groups.md)，建群时可选头像和填写介绍。邮箱账号可按用户 ID 添加联系人。演示账号和邮箱账号的群聊彼此独立。邮箱账号之间的私聊仍待接入。

**接手开发请先读 [开发交接](Docs/Handoff.md) 和 [工程约定](AGENTS.md)。**

Windows x64 首次打开 Android 工程前，在仓库根目录运行以下命令恢复 [四种 Android 架构的原生依赖](Client_Android/lib_core/README.md#原生依赖快速恢复)。仅安装过 ARM64 依赖的开发机也需再执行一次。默认 APK 包含 armeabi-v7a、arm64-v8a、x86 和 x86_64。

```powershell
powershell.exe -NoProfile -File .\Client_Android\tools\restore_native_deps.ps1
```

## Windows CLI 启动入口

独立邮箱版解压后双击 `Ripple.exe`，内置服务器地址和公开 CA。登录后按 F3 选好友，Enter 聊天，Ctrl+O 发送附件，F6 选择附件后按 Enter 确认打开。打包和快捷键见[邮箱版说明](Client_Windows/README.md#邮箱账号)。

使用包含服务端的 Windows x64 包时先完整解压，再运行对应脚本。使用源码时先按[联调说明](Docs/Connection.md#在-windows-上运行-alice-与-bob)构建。旧版本不支持邮箱密码登录。

| 环境 | 启动方式 | 验证方式 |
| --- | --- | --- |
| 云端邮箱 | [launch_client_email.cmd](launch_client_email.cmd) | 按 R 注册，邮件仅用于注册。登录用邮箱和密码，Q 保留会话，L 退出登录 |
| 腾讯云 | [launch_client_remote.cmd](launch_client_remote.cmd)，无需在本机开服 | 申请后输入[固定演示码](Docs/HostedDemo.md) |
| 本地 | 先开启 [launch_server.cmd](launch_server.cmd)，再运行 [launch_client_local.cmd](launch_client_local.cmd) | 在本机服务端窗口查看 |

两个演示入口均可选择 Alice 或 Bob。手机使用默认账户 Alice 时，电脑选 Bob 即可互聊。改过昵称后仍按原账号登录。只检查连接可运行 `.\launch_client_remote.cmd probe` 或 `.\launch_client_local.cmd probe`，无需验证码。

登录后在「最近会话」按 **Enter** 打开私聊，输入文字后按 **Enter** 发送。**F1** 打开帮助，**F3** 查看联系人，**F4** 编辑自己的昵称和头像。聊天中按 **Ctrl+O** 输入附件路径，按 **↑** 选择消息，按 **Delete** 仅为自己删除，按 **u** 为双方撤回自己发出的消息。详见[快捷键和命令](Docs/Connection.md#终端快捷键和命令)。

## Android 与 Windows 双账号演示

全新安装的 Android 已预设[共享主机演示环境](Docs/HostedDemo.md)，无需 SSH 接收窗口。本版[演示服务](Server/src/demo.rs)的 Alice 和 Bob 共用固定测试码，仍须先申请验证码。旧版服务按终端实际显示的数字登录。下列步骤用于改连本机 Windows 服务。

1. 手机和电脑接入同一局域网。在电脑运行 [launch_server.cmd](launch_server.cmd)，保留服务端窗口。
2. 手机首次打开涟音，在登录页版本号上 1.2 秒内连点 5 次，输入[六位调试密码](Docs/Android.md#调试入口与会话边界)进入调试页，按窗口提示填写地址和端口，导入公开的 `ca.pem`，核对指纹并测试连接，成功后点击「保存」。
3. 手机登录页切换至演示账号并选择 Alice，电脑运行 [launch_client_local.cmd](launch_client_local.cmd) 选择 Bob。分别申请验证码，按服务端窗口提示登录。手机点对方会话，电脑在「最近会话」按回车进入聊天。
4. 手机点笑脸打开表情面板，点回形针选图。输入为空时，轻点右侧按钮切换语音和圆形视频，按住录制，松手发送，左滑取消，上滑锁定。首次授权后需重新按住。电脑收到附件后使用 `/save 消息号 新文件路径` 保存，例如 `/save 2 photo.jpg`。请使用本次更新的服务端和客户端。
5. 手机点侧栏头像可编辑自己的昵称和头像，点聊天顶部栏头像可查看对方资料。私聊进入和返回资料页时，只有头像使用共享元素动画。
6. 收到消息时先停留在会话列表，检查未读数。打开聊天看到消息后，发送端应显示双勾。长按气泡选择「删除」并确认，默认清除本账号的服务器副本，自己的其他设备同步移除。本人发送的消息还可勾选「同时为对方删除」。

在线时服务端向双方推送消息。Android 返回前台会补齐遗漏消息。会话列表左上角的三横线按钮打开侧栏，可切换应用主题、进入系统设置或查看开源许可。点击「退出登录」后需确认才会注销。详见 [跨端联调和版本兼容](Docs/Connection.md)。

## 仅用 Windows 演示

先运行 `launch_server.cmd`，再从同一目录打开两次 `launch_client_local.cmd`，分别选 Alice 和 Bob。按服务端窗口提示输入演示验证码。两边分别按回车打开聊天。按 **F10** 并确认可退出客户端。本地开服需要 Git for Windows 或 OpenSSL 3。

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
| [Client_Windows](Client_Windows/) | Rust 命令行客户端，提供 `probe` 连接检查、`demo` 交互式私聊与行命令、`login` 邮箱好友聊天和 `ripple-email` 独立分发入口 |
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
