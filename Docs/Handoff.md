# 涟音 Ripple · 开发交接

## 2026-12-26 · 私聊通话、联系人备注和输入体验

- **服务器**　23:15 正式 TCP 7444 已升级到[迁移 0014](Deployment.md)，7443 保持关闭。Linux 38 项测试及三个平台公网鉴权边界验证通过。Windows 本地另跑了 28 项服务端单测，隔离 MySQL 验证了两端响铃、先接通者独占、双向信令、拒绝越权和仅本人同步的联系人备注。
- **音视频**　[通话说明](Calls.md)涵盖 Android 前台和 Windows 桌面的好友私聊。两端使用 Google WebRTC，FFmpeg 的音频 DSP 计算本地麦克风电平。仅支持网络可直达的端点，无 STUN/TURN、中继、系统后台来电和持久化通话记录。Windows 的 WebView2 模拟音视频双端测试、Android 无窗口模拟器双端合成视频解码通过，手机与电脑之间的真实音视频尚未实测。
- **联系人**　他人资料页及桌面好友菜单可修改自己的备注。再次编辑清空会恢复原昵称。服务端按联系人关系的两端分别保存，原昵称仍可搜索。
- **Android**　播放语音时进度条原位替换波形。模拟器打开真实输入法时，旧版短列表在播放时上移 168 px，新版从开始到播放结束首行均保持在 159 px，顶栏高度为 0。长列表 45 次采样的滚动位置和顶栏阴影也保持不变。
- **文字草稿**　Android 增加 1.1 秒停输提交，CLI 接入私聊和群聊续写、发送与清空。CLI 的未确认文字仅驻留内存，强制中断可能丢失。
- **验证**　四架构 Release 通过 65 个 JNI 接口、DEX、R8 及 16 KiB 对齐检查。API 37 无窗口模拟器覆盖安装、散列及冷启动通过。145 项 Android 单测通过，Lint 0 错误、48 条警告。Rust 工作区 97 项通过、7 个按需用例，另跑 JVM 回调、桥接、通话媒体、桌面会话、隔离 MySQL 和真实 Release CLI 的草稿同步。Clippy 全工作区通过。草稿测试中的 Android 端由协议客户端模拟。
- **产物**　[Android](../Builds/Android/Ripple.apk) 65.88 MiB，每种 ABI 的自研原生代码仍只有一个 `libripple.so`。WebRTC 和两个 CameraX 原生库独立打包。[桌面便携版](../Builds/Windows/RippleDesktop.zip)、[命令行](../Builds/Windows/ripple-cli.exe)、独立登录程序和 Windows 服务程序已更新。手机拿走时装的是 `a683b84`，本轮通话版尚未装到真机。
- **交付与复测**　`dev` 在 `a683b84` 基础上加入通话、备注、草稿同步和语音播放修复，五个发布产物随 Git LFS 分发。真机复测时先覆盖安装本轮 APK，重点检查输入法展开时播放语音、与 CLI 双向续写草稿，以及同一局域网内用两个好友账号进行手机与桌面端通话。

## 同日 · Android 原生代码迁移

- **构建**　移除本仓库自研 C++、JNI 转发文件和 Android CMake 目标。Gradle 使用 cargo-ndk 将 Rust `cdylib` 按 ABI 打包，原有 Java 接口不变。SQLite 仍为官方 3.55.0 C 源码，由 `cc` 静态编入同一 `libripple.so`。CameraX 的两个自带库保留。旧 OpenSSL、Protobuf C++ 和 Abseil 离线开发包已由精简的 SQLite 源码与 protoc 工具包取代。见[依赖和测试](../Client_Android/lib_core/README.md)。
- **本地数据**　保留 Reader 风格 Java API、现有数据库结构及加密流程。数据库和语句由所属线程管理。调试入口继续验证原有盐、迭代次数和校验值，使用 ring 校验，不轮换密码。
- **验证**　Windows 上 13 项 Rust 测试、单独的 JVM 回调测试、`-Xcheck:jni` 桥接检查和 17 项聊天历史宿主测试通过。未提供真实调试入口密码文件，未运行该可选用例。Android 131 项测试通过，Lint 无错误、48 条警告。四架构 Release 已通过 58 个 JNI 接口、DEX 和 16 KiB 对齐检查，安装到 API 37 的 16 KiB x86_64 模拟器，安装包散列一致，启动页进入前台。PJX110 已保留数据覆盖安装该迁移版，复核手机和本机 APK 散列一致。

## 同日 · MD3、Rust 通信与 Windows 桌面

- **分支**　GitHub `dev_m2` 已备份 MD2 版 `ee4bf13`，核对远端指针和 LFS 对象。`dev` 的 [Builds](../Builds/) 通过 Git LFS 分发四架构 Android 安装包、桌面便携包和服务端。当时未修改 CLI。
- **Android**　[设计约定与验收](Design.md)和 `AGENTS.md` 已收录四项偏好及原句。标准 MD3 外观页取代旧编辑器，提供五套完整色彩方案、明暗模式和可选壁纸配色。默认取自 Logo 紫，取消任意调色。主页从 840 dp 起列表和详情并排，从 1200 dp 起增加导航栏。侧栏、聊天及多选行为见[会话管理](Dialogs.md)。
- **手机**　PJX110 已从 `193e29a` 的语言名称版 保留数据升级到本地 `dist/Ripple-20261226-eventcenter-Android-release.apk`。安装后设备 APK 与本地文件的 SHA-256 一致。其后已升级至上述 Rust JNI 版。
- **语言切换**　新增 Kotlin [EventCenter](../Client_Android/app/src/main/java/com/roy/android/ripple/base/EventCenter.kt)。事件接口统一为 `subscribe`、`unsubscribe`、`broadcast`，宿主销毁时自动取消订阅。语言偏好变化和系统配置回调由宿主统一处理。有效语言改变时保留宿主、窗口和通信会话，按路由重建虚拟页。只改偏好时刷新选中项和设置摘要。详见 [Android 说明](Android.md#启动语言和备份)。
- **语言验证**　131 项单测通过，Lint 0 错误、48 个警告。API 37 模拟器切换五种语言和跟随系统，未出现宿主重建。已登录真机和旧系统上的语言切换仍待复核。
- **桌面**　[Windows 客户端](../Client_Windows/README.md)使用 Rust、Win32、Direct2D、DirectWrite 与原生输入框。便携包 [RippleDesktop.zip](../Builds/Windows/RippleDesktop.zip) 已核验 x64 可执行文件、许可和依赖声明。界面目前为简体中文，离屏渲染和工作线程联调已通过，真实键鼠、输入法、托盘与通知仍待人工验收。
- **通信**　Android 与 Windows 桌面使用 [Client_Core](../Client_Core/README.md)，CLI 使用独立的 Rust 连接。Android 继续使用原有 Java 接口及本地存储。Windows 工作区 `cargo test --locked --workspace` 报告 67 项通过，另有按需运行的集成测试。fmt、Clippy 和协议检查通过。隔离 MySQL 已验证三端同时在线、桌面续期、登录替换、退出、草稿、机器人、群聊和媒体，桌面加密会话可恢复。
- **服务端**　21:01 曾部署 [0013 桌面会话](Deployment.md)，原 7443 继续关闭。Linux 30 项测试及三种平台标识的公网 TLS 握手和未授权拒绝检查通过。本轮线上检查没有发送真实邮件。重启主机后需确认服务状态，未改变原有手动启动配置。
- **后续**　优先收集手机试用反馈，复核原生桌面输入和窗口行为。下载构建产物时请确保已拉取 Git LFS 对象。`dist/` 仅在本机可用。

## 功能索引

- [Android 开发与验证](Android.md)包括登录、缓存、草稿恢复、头像与聊天交互。[会话管理与机器人](Dialogs.md)记录归档、按范围删除及回声策略。[协议目录](../Protocol/ripple/v1/)维护线上的 Protobuf 契约。
- [连接说明](Connection.md#websocket-握手约定)允许未来浏览器通过 HTTP 建立 WebSocket，业务仍走 Protobuf RPC。Web 和 iOS 暂不开发，iOS 方向为 Swift + UIKit。

## 待完成

- 旧版 Android 存储写权限、真机长图裁剪与快速收发入场观感待复核。接入外部 AI 前按[机器人说明](Dialogs.md#ripple-bot)处理超时、计费和去重。
- 用隔离账号补测真实超时后手动重试、删除并验证关联缓存失效、长录音和视频草稿重启恢复。尚未实现持久化待发队列。
- 在 PJX110 按 [Android 验收](Android.md#共用资料页) 复核图标时序和快速返回，再检查相机、不同输入法、录音回放和长列表帧耗时。群媒体、群已读和入群审批仍未实现。附件共用容量为 128 MiB，旧附件回收仍需设计。
