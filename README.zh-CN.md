# 涟音 · Ripple

[English](README.md) · **简体中文** · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md) · [한국어](README.ko.md)

涟音是一款支持自建服务的即时通信应用，支持好友私聊、群聊和逐条已读。五个原生客户端通过 TCP/TLS 连接 Rust 服务端，网页版通过 WSS 连接同一服务。各端使用 [Ripple Language](Language/README.md) 定义的二进制 RPC。

[官网](https://www.stupidxp.icu/ripple/) · [下载客户端](https://www.stupidxp.icu/ripple/#downloads) · [打开网页版](https://www.stupidxp.icu/ripple/web/) · [Roy 空间](https://www.stupidxp.icu/)

> 本分支的服务端与六端客户端采用全新的 [RL Layer 1](Docs/Protocol.md)，与上一版服务不兼容。服务重置后请更新客户端并重新注册，原账号和聊天记录不迁移。上线情况见[部署记录](Docs/Deployment.md)。

## 开始使用

| 平台 | 安装与启动 |
| --- | --- |
| Android 7.0 及以上 | 不确定设备架构时，下载[兼容包](Builds/Android/Ripple.apk)。也可单独安装 [arm64-v8a](Builds/Android/Ripple-arm64-v8a.apk)、[armeabi-v7a](Builds/Android/Ripple-armeabi-v7a.apk)、[x86_64](Builds/Android/Ripple-x86_64.apk) 或 [x86](Builds/Android/Ripple-x86.apk)。 |
| Windows x64 桌面 | 解压 [RippleDesktop.zip](Builds/Windows/RippleDesktop.zip)，运行 `RippleDesktop.exe`。可与手机、CLI 同时登录。详见[桌面说明](Client_Windows/README.md)。 |
| Ubuntu x86_64 桌面 | 解压 [Linux 桌面包](Builds/Linux/Ripple-Desktop-Linux-x86_64.tar.gz)，进入 `Ripple-Desktop` 目录运行 `./ripple-desktop`。支持 WSLg，需要 Python 3、PyGObject 和 GTK 4.8 及以上，见[安装说明](Client_Linux/desktop/README.md)。 |
| Windows x64 命令行 | 直接运行 [ripple-email.exe](Builds/Windows/ripple-email.exe)。按 R 注册，F3 选择联系人，Enter 开始聊天，F1 查看快捷键。 |
| Linux x86_64 命令行 | 解压 [Linux 终端包](Builds/Linux/Ripple-CLI-Linux-x86_64.tar.gz)，进入 `Ripple-CLI` 目录运行 `./ripple-email`。支持纯终端和 WSL，见[使用说明](Client_Linux/README.md)。 |
| [网页版](Client_Web/) | 在[涟音官网](https://www.stupidxp.icu/ripple/)点击[打开网页版](https://www.stupidxp.icu/ripple/web/)，使用已有账号的邮箱和密码登录。支持会话列表、好友加密文字、已加入群聊的文字消息、Ripple Bot、未读与已读提示、私聊输入状态和 Bot 思考状态。 |
| 自建服务 | 按[连接与运行](Docs/Connection.md)配置 MySQL、TLS 和发信服务，再启动 [Rust 服务端](Server/README.md)。首次切换至 RL 时请先核对[存储要求](Docs/Database.md)。 |

Windows 与 Linux [命令行客户端](Client_CLI/README.md#语言与个人资料)可用 F7 切换语言，F4 编辑个人资料。裁剪头像时用方向键移动，按 `+` 或 `-` 缩放。Android 端会排版 Ripple Bot 的 AI 回答，保留普通消息原文。帮助中心解释了换设备或重新登录后[部分历史消息无法解密](Docs/PrivateChats.md)的原因。

### 账号与设备

官网提供的原生客户端默认连接正式服务，内置公开 CA。首次注册需要邮箱验证码，之后使用邮箱和密码登录。使用网页版前，请先在原生客户端注册、添加好友或加入群聊。附件收发、通话、重设密码和跨端草稿也请使用原生客户端。

每个平台保留一个会话，六端可以同时登录。同一平台重新登录会替换原会话，不同浏览器共用一个 Web 名额。

通知中心汇集好友申请、入群审批和设备安全提醒。在新设备的「设备与安全」中申请[同步加密历史](Docs/PrivateChats.md#可信设备同步)，再用仍能读取旧消息的设备打开通知中心，核对两端安全码完全一致后批准。命令行客户端按 [F8，再按 D](Client_CLI/README.md#通知中心与历史授权)。**换机前，请确认至少有另一个平台能读取需要保留的历史。**

在 Android 或 Windows 桌面登录页选择[重设密码](Docs/Email.md#重设密码)，CLI 登录菜单按 F。重设成功后，所有设备都需要使用新密码重新登录。重设密码同时撤销所有原会话，无法用它们为新设备授权。未提供离线备份或恢复密钥。

### 试发第一条消息

**只有一个账号也能试聊。** 在联系人中打开 **Ripple Bot**，发送 `/echo 你好` 测试回声。服务端配置[智谱问答](Server/bot/README.md)后，阅读提示并发送 `/agree` 即可直接用普通文字对话。智谱会收到本条文字和最近最多六轮有效问答。`/reset` 清空上下文，`/stop` 关闭 AI。图片、语音和视频只回声。

使用两个账号联调时，用用户 ID 或完整邮箱查找对方，再申请好友，对方通过后打开私聊。停留在会话列表观察未读数，进入聊天核对逐条已读。手机可选图、录制语音或圆形视频，CLI 可用 Ctrl+O 选附件、F6 预览。

与好友私聊时，**已受理**表示服务器已将加密请求保存到队列，**已发送**表示消息已写入会话。掉线重连后，Ripple 会[查询原请求](Docs/MessageDelivery.md)，并补齐消息、回执和删除记录，无须手动重发。

## Android 常用操作

- **管理会话**　长按进入多选，可置顶、免打扰、归档或删除。点左上角叉号或按返回退出选择。首页向右拖动可拉开侧栏。
- **查看归档**　左滑会话即可归档。归档入口默认隐藏，在首页顶部下拉至提示变色后松手，再点「已归档的会话」。在归档页左滑可移回首页。
- **好友通话**　Android 前台与 Windows 桌面支持[一对一语音和视频](Docs/Calls.md)。优先直连，支持自建 STUN/TURN。使用中继前请先验证云端监听和中继端口公网可达。
- **搜索消息**　Android 首页搜索已缓存的聊天正文，点结果跳到对应消息。启动时后台刷新记录，断网可查已缓存部分。退出登录会清除本机历史、草稿和发件箱。
- **群聊媒体**　Android 群聊可发送图片、语音和圆形视频，Windows 桌面可选取媒体文件。离群期间的消息和附件在重新加入后仍不可见。
- **桌面媒体**　点击图片、语音或视频直接在涟音内查看或播放，支持在发送前预览。语音气泡只标注时长秒数。
- **公开个签**　在本人资料编辑，最多 140 个字符，留空清除。所有登录用户都能查看。联系人列表第二行显示个签。
- **联系人备注**　Android 好友资料页和 Windows 桌面聊天详情可修改备注，其他人看不到。清空会恢复昵称。
- **继续写草稿**　输入暂停后，私聊或群聊的文字草稿同步到本人账号。可在 Android、Windows 桌面和 CLI 继续编辑。未发送的图片、语音和视频仅保存在本机。
- **查看和更换头像**　点侧栏头像打开本人资料，或点私聊顶栏头像打开对方资料。点资料页头像看大图，双指缩放，拖动查看。点本人头像旁的相机可拍照或从相册选图，裁剪预览后再保存。
- **分享二维码**　个人码默认使用 ID，手动切换到邮箱码后扫码者可以看到邮箱。打开个人码或群码，点底部「保存到相册」，图片会写入 `Pictures/Ripple`。

### 删除会话前

默认删除会话会从自己的列表中隐藏该聊天并清除自己的草稿，重新进入仍可查看历史。当所选项目全是有消息记录的私聊时，可以勾选「为对方删除」。

**勾选并确认后，双方都会失去确认框打开时已有的全部聊天记录，包括对方发来的消息。** 之后到达的新消息、对方的草稿及好友关系保留。群聊和混合选择没有这个选项。

单条消息的撤回仍限本人发送的内容。删除或撤回无法清除他人已另存的文件或截图。详见[会话、草稿与机器人](Docs/Dialogs.md)和[消息语义](Docs/Message.md)。

## 开发与自建

接手开发请先读[开发交接](Docs/Handoff.md)和[工程约定](AGENTS.md)。

各端的[真人私聊文字](Docs/PrivateChats.md)强制端到端加密，原生客户端还加密私聊附件和同步草稿。服务器保存密文。新登录设备默认只能解密登记密钥后收到的消息，经另一台设备核对安全码并授权后，还可读取该设备能解密且仍有权访问的旧私聊。群聊、机器人、通话记录和投递元数据仍由服务端处理。

当前源码包含[群主编辑资料、入群审批及群消息已读统计](Docs/Groups.md)，支持[私聊输入、录制和 Bot 思考提示](Docs/Protocol.md#私聊动态)。Android 在系统允许时支持[后台来电与消息提醒](Docs/Calls.md#android-后台接收)。后续计划包括 @ 提及和逐条群已读名单。

### 安装包与源码

`Builds/` 提供 MD3 版 Android 安装包、Windows 与 Linux 桌面和命令行客户端，以及 [Windows 服务端](Builds/Windows/ripple-server.exe)。自建服务需按[数据库说明](Docs/Database.md#初始化与启动)在空库中执行 [Layer 1 建表脚本](Server/migrations/mysql/0001_layer1.sql)。MD2 版保存在 `dev_m2`。

若克隆后拿到的是只有几行文字的指针文件，请安装 [Git LFS](https://git-lfs.com/) 并在仓库根目录执行 `git lfs pull --include="Builds/**"`。

自建网页版时，HTTPS 站点提供静态页面，反向代理将同源的 `/ripple/web/rpc` 升级请求经 TLS 转发到本机 Ripple 服务。官网方案复用 TCP 7444，见[浏览器连接](Docs/Protocol.md#浏览器连接)。

Windows x64 首次打开 Android 工程前，在仓库根目录运行以下命令恢复 [SQLite 源码](Client_Android/lib_core/README.md#原生依赖快速恢复)。Rust 直接导出 JNI，静态链接官方 SQLite C 源码。每个架构仅生成一个自研 `libripple.so`，CameraX 自带库独立保留。默认 APK 包含 armeabi-v7a、arm64-v8a、x86 和 x86_64。

```powershell
powershell.exe -NoProfile -File .\Client_Android\tools\restore_native_deps.ps1
```

从源码构建后，可使用 [launch_client_email.cmd](launch_client_email.cmd) 和 [launch_server.cmd](launch_server.cmd) 启动客户端及服务端。独立分发包的 `Ripple.exe` 与仓库内的 `ripple-email.exe` 对应。当前端口与上线记录见[部署记录](Docs/Deployment.md)。

## 工程入口

| 目录 | 职责 |
| --- | --- |
| [Language](Language/README.md) | 自研 RL 编译器、二进制运行库及示例 |
| [Protocol](Protocol/) | RL 契约、Rust 共享帧编解码、TLS 和互通检查 |
| [Server](Server/) | Rust/Tokio 服务端、邮箱认证、消息与会话同步、机器人及 MySQL 8.4 存储 |
| [Client_Core](Client_Core/) | Android、两个桌面端与两种 CLI 共享的 Rust 通信核心 |
| [Client_Android](Client_Android/) | Android 7.0 起，标准 Material Design 3、MVP、Kotlin 布局和 Java/JNI 桥接 |
| [Client_CLI](Client_CLI/) | Rust 命令行客户端，提供 `probe` 连接检查、`login` 邮箱账号和 `ripple-email` 独立分发入口 |
| [Client_Linux](Client_Linux/) | Linux x86_64 的 [GTK 桌面版](Client_Linux/desktop/)和终端版，终端复用 Client_CLI |
| [Client_Windows](Client_Windows/) | 原生 Rust 桌面端，Win32、Direct2D、DirectWrite 和系统输入框 |
| [Client_Web](Client_Web/) | HTTPS 网页、WSS 连接、浏览器端 RL 编解码与好友文字加密 |
| [Builds](Builds/) | Git LFS 托管的 Android 四架构包和兼容包、Windows 桌面、CLI 和服务端程序及 Linux 桌面和终端压缩包 |
| [Website](Website/) | Roy 空间、涟音官网及[下载发布说明](Docs/Website.md) |
| [Docs](Docs/) | 交接、设计、验收和已确认的产品决策 |

[设计与验收](Docs/Design.md) · [架构](Docs/Architecture.md) · [通信协议](Docs/Protocol.md) · [消息语义](Docs/Message.md) · [同步](Docs/Synchronization.md) · [安全](Docs/Security.md) · [数据库](Docs/Database.md) · [Android](Docs/Android.md)

## 设计参考与致谢

感谢 [pinealctx/nexus-proto](https://github.com/pinealctx/nexus-proto) 提供的协议设计参考，尤其是用两个用户 ID 确定性生成私聊会话 ID 的方法。Ripple 独立定义通信协议、逐条回执与同步逻辑。

Android 交互参考 [Reader](https://github.com/iqosjay/Reader)，扫码参考 [MFA](https://github.com/iqosjay/MFA)。聊天输入、长按消息操作和已读标记参考 [Telegram Android 的 ChatActivity](https://github.com/TelegramMessenger/Telegram-Android/blob/master/TMessagesProj/src/main/java/org/telegram/ui/ChatActivity.java)。Android 与 Windows 桌面共用其静态表情和 Unicode 映射。来源、许可与公开分发前的注意事项见[离线表情](Docs/Emoji.md)。

## 开源许可

Copyright © 2026 Roy (iqosjay)

Ripple 自研代码按 [GNU General Public License v3.0](LICENSE)（SPDX `GPL-3.0-only`）发布。第三方组件及素材保留各自的许可和版权声明。

Android 工程包含 [Gradle Wrapper 9.5.0](https://github.com/gradle/gradle/tree/v9.5.0)，遵循 Apache-2.0。保留上游脚本中的声明和 Wrapper JAR 内的许可文本。

Android Debug 和 Release 共用 [Reader 的公开签名文件](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/signing/roy_pub.jks)。任何人都能用这个身份签名，请从可信来源获取安装包。详见 [签名说明](Docs/Android.md)。
