# 涟音 · Ripple

涟音是一款可自建服务的即时通信应用，面向原生 Android 和 Windows 命令行用户。当前可用 Alice 和 Bob 体验实时私聊。Android 可发送文字、表情、图片、语音和圆形视频，Windows CLI 可发送文字并接收和保存附件。演示默认使用内存。启用 [MySQL 8.4 持久化](Docs/Database.md) 后，服务重启并重新登录可取回私聊历史和附件。[邮箱注册、登录与会话恢复](Docs/Email.md) 使用独立服务端入口，正式账号的联系人和聊天尚未接入。

**接手开发请先读 [开发交接](Docs/Handoff.md) 和 [工程约定](AGENTS.md)。**

## Android 与 Windows 双账号演示

1. 手机和电脑接入同一局域网。在电脑运行 [launch_server.cmd](launch_server.cmd)，保留服务端窗口。
2. 手机首次打开涟音，在登录页版本号上 1.2 秒内连点 5 次，输入[六位调试密码](Docs/Android.md#调试入口与会话边界)进入调试页，按窗口提示填写地址和端口，导入公开的 `ca.pem`，核对指纹并测试连接，成功后点击「保存」。
3. 手机登录页切换至演示账号并选择 Alice，电脑运行 [launch_client.cmd](launch_client.cmd) 选择 Bob。在服务端窗口查看各自的临时验证码，分别登录。手机点 Bob 进入聊天，电脑输入文字后按回车发送。
4. 手机点笑脸打开表情面板，点回形针选图。输入为空时，轻点右侧按钮切换语音和圆形视频，按住录制，松手发送，左滑取消，上滑锁定。首次授权后需重新按住。电脑收到附件后使用 `/save 消息号 新文件路径` 保存，例如 `/save 2 photo.jpg`。请使用本次更新的服务端和客户端。
5. 点击侧栏头像查看自己的资料，点击聊天顶部栏头像查看对方资料。两处共用同一个资料页。私聊进入和返回资料页时，只有头像使用共享元素动画。

在线时服务端向双方推送消息。Android 返回前台会补齐遗漏消息。会话列表左上角的三横线按钮打开侧栏，可切换应用主题、进入系统设置或查看开源许可。点击「退出登录」后需确认才会注销。详见 [跨端联调和版本兼容](Docs/Connection.md)。

## 仅用 Windows 演示

按 [构建与联调说明](Docs/Connection.md) 生成 Release 程序，或将 Windows 演示包解压到可写目录。先运行 `launch_server.cmd`，再从同一目录打开两次 `launch_client.cmd`，分别选 Alice 和 Bob。按服务端窗口提示输入各自的临时验证码。登录后按回车发送文字，用 `/quit` 退出。

## 产品目标

- 邮箱验证码登录。Android 与 Windows CLI 可同时在线。
- 私聊和群聊支持文本、Unicode 表情、@ 提及、图片、语音消息和文件。音视频通话首版面向两人。
- 消息由服务器可靠保存。设备离线期间的消息将在上线后同步，新设备可恢复账号有权查看的历史。
- 每条消息区分已发送、已送达和已读。群消息作者可查看该条消息的已读人数和名单。
- 删除会同步到自己的所有设备，其他参与者的副本不受影响。传输加密与本地加密不等于端到端加密。

## 工程入口

| 目录 | 职责 |
| --- | --- |
| [Protocol](Protocol/) | Protobuf v1 契约、Rust 共享帧编解码、TLS 和静态检查 |
| [Server](Server/) | Rust/Tokio 服务端、连接测试和 MySQL 8.4 私聊存储 |
| [Client_Android](Client_Android/) | Android 7.0 起，Material Design 2、MVP、Kotlin 布局和 C++17 核心 |
| [Client_Windows](Client_Windows/) | Rust 命令行客户端，提供 `probe` 连接检查和 `demo` 双账号私聊 |
| [Docs](Docs/) | 交接、设计、验收和已确认的产品决策 |

[架构](Docs/Architecture.md) · [通信协议](Docs/Protocol.md) · [消息语义](Docs/Message.md) · [同步](Docs/Synchronization.md) · [安全](Docs/Security.md) · [数据库](Docs/Database.md) · [Android](Docs/Android.md)

## 设计参考与致谢

感谢 [pinealctx/nexus-proto](https://github.com/pinealctx/nexus-proto) 提供的协议设计参考，尤其是用两个用户 ID 确定性生成私聊会话 ID 的方法。Ripple 独立定义通信协议、逐条回执与同步逻辑。

Android 交互参考 [Reader](https://github.com/iqosjay/Reader)，扫码参考 [MFA](https://github.com/iqosjay/MFA)。聊天输入参考 [Telegram Android](https://github.com/TelegramMessenger/Telegram-Android)，内置其静态表情、Unicode 映射和适配后的解码器。来源、许可与公开分发前的注意事项见 [Android 离线表情](Docs/Emoji.md)。

## 开源许可

Copyright © 2026 Roy (iqosjay)

Ripple 自研代码按 [GNU General Public License v3.0](LICENSE)（SPDX `GPL-3.0-only`）发布。第三方组件及素材保留各自的许可和版权声明。

Android 工程包含 [Gradle Wrapper 9.5.0](https://github.com/gradle/gradle/tree/v9.5.0)，遵循 Apache-2.0。保留上游脚本中的声明和 Wrapper JAR 内的许可文本。

Android Release 使用 [Reader 的公开签名文件](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/signing/roy_pub.jks)。任何人都能用这个身份签名，请从可信来源获取安装包。详见 [签名说明](Docs/Android.md)。
