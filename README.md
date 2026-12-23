# 涟音 · Ripple

涟音是一款可自建服务的即时通信应用，面向原生 Android 和 Windows 命令行用户。项目处于协议与数据模型设计阶段，尚未提供可运行的发行版。

**接手开发请先读 [开发交接](Docs/Handoff.md) 和 [工程约定](AGENTS.md)。**

## 核心体验

- 邮箱验证码登录。Android 与 Windows CLI 可同时在线。
- 私聊和群聊支持文本、Unicode 表情、@ 提及、图片、语音消息和文件。音视频通话首版面向两人。
- 消息由服务器可靠保存。设备离线期间的消息将在上线后同步，新设备可恢复账号有权查看的历史。
- 每条消息区分已发送、已送达和已读。群消息作者可查看该条消息的已读人数和名单。
- 删除会同步到自己的所有设备，其他参与者的副本不受影响。传输加密与本地加密不等于端到端加密。

## 工程入口

| 目录 | 职责 |
| --- | --- |
| [Protocol](Protocol/ripple/v1/) | 客户端与服务端共享的 Protobuf v1 定义 |
| [Server](Server/) | Rust 服务端与 PostgreSQL 数据模型 |
| [Client_Android](Client_Android/) | Android 7.0 起，Material Design 2、MVP、Kotlin 布局和 C++17 核心 |
| `Client_Windows/` | Windows CLI 预留工作区 |
| [Docs](Docs/) | 交接、设计、验收和已确认的产品决策 |

[架构](Docs/Architecture.md) · [通信协议](Docs/Protocol.md) · [消息语义](Docs/Message.md) · [同步](Docs/Synchronization.md) · [安全](Docs/Security.md) · [数据库](Docs/Database.md) · [Android](Docs/Android.md)

## 设计参考与致谢

感谢 [pinealctx/nexus-proto](https://github.com/pinealctx/nexus-proto) 提供的协议设计参考，尤其是用两个用户 ID 确定性生成私聊会话 ID 的方法。Ripple 独立定义通信协议、逐条回执与同步逻辑。

Android 交互参考 [Reader](https://github.com/iqosjay/Reader)，扫码参考 [MFA](https://github.com/iqosjay/MFA)，聊天布局和 Unicode 表情映射参考 [Telegram Android](https://github.com/TelegramMessenger/Telegram-Android)。具体组件及素材的来源和使用条件须在引入时核对。

## 开源许可

Copyright © 2026 Roy (iqosjay)

Ripple 自研代码按 [GNU General Public License v3.0](LICENSE)（SPDX `GPL-3.0-only`）发布。第三方组件及素材保留各自的许可和版权声明。
