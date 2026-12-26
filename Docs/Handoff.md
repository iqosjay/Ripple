# 涟音 Ripple · 开发交接

## 2026-12-26 · Android 原生代码迁移

- **构建**　移除本仓库自研 C++、JNI 转发文件和 Android CMake 目标。Gradle 使用 cargo-ndk 将 Rust `cdylib` 按 ABI 打包，原有 Java 接口不变。SQLite 仍为官方 3.55.0 C 源码，由 `cc` 静态编入同一 `libripple.so`。CameraX 的两个自带库保留。旧 OpenSSL、Protobuf C++ 和 Abseil 离线开发包已由精简的 SQLite 源码与 protoc 工具包取代。见[依赖和测试](../Client_Android/lib_core/README.md)。
- **本地数据**　保留 Reader 风格 Java API、现有数据库结构及加密流程。数据库和语句由所属线程管理。调试入口继续验证原有盐、迭代次数和校验值，使用 ring 校验，不轮换密码。
- **验证**　Windows 上 13 项 Rust 测试、单独的 JVM 回调测试、`-Xcheck:jni` 桥接检查和 17 项聊天历史宿主测试通过。未提供真实调试入口密码文件，未运行该可选用例。Android 131 项测试通过，Lint 无错误、48 条警告。四架构 Release 已通过 58 个 JNI 接口、DEX 和 16 KiB 对齐检查，安装到 API 37 的 16 KiB x86_64 模拟器，安装包散列一致，启动页进入前台。迁移版未覆盖安装到手机。

## 同日 · MD3、Rust 通信与 Windows 桌面

- **分支**　GitHub `dev_m2` 已备份 MD2 版 `ee4bf13`，核对远端指针和 LFS 对象。`dev` 的 [Builds](../Builds/) 通过 Git LFS 分发四架构 Android 安装包、桌面便携包和服务端。既有 CLI 程序保持不变。
- **Android**　[设计约定与验收](Design.md)和 `AGENTS.md` 已收录四项偏好及原句。标准 MD3 外观页取代旧编辑器，提供五套完整色彩方案、明暗模式和可选壁纸配色。默认取自 Logo 紫，取消任意调色。主页从 840 dp 起列表和详情并排，从 1200 dp 起增加导航栏。侧栏、聊天及多选行为见[会话管理](Dialogs.md)。
- **手机**　PJX110 已从 `193e29a` 的语言名称版 保留数据升级到本地 `dist/Ripple-20261226-eventcenter-Android-release.apk`。安装后设备 APK 与本地文件的 SHA-256 一致。手机上保留事件接口改名前的 EventCenter 版。
- **语言切换**　新增 Kotlin [EventCenter](../Client_Android/app/src/main/java/com/roy/android/ripple/base/EventCenter.kt)。事件接口统一为 `subscribe`、`unsubscribe`、`broadcast`，宿主销毁时自动取消订阅。语言偏好变化和系统配置回调由宿主统一处理。有效语言改变时保留宿主、窗口和通信会话，按路由重建虚拟页。只改偏好时刷新选中项和设置摘要。详见 [Android 说明](Android.md#启动语言和备份)。
- **语言验证**　131 项单测通过，Lint 0 错误、48 个警告。API 37 模拟器切换五种语言和跟随系统，未出现宿主重建。已登录真机和旧系统上的语言切换仍待复核。
- **桌面**　[Windows 客户端](../Client_Windows/README.md)使用 Rust、Win32、Direct2D、DirectWrite 与原生输入框。便携包 [RippleDesktop.zip](../Builds/Windows/RippleDesktop.zip) 已核验 x64 可执行文件、许可和依赖声明。界面目前为简体中文，离屏渲染和工作线程联调已通过，真实键鼠、输入法、托盘与通知仍待人工验收。
- **通信**　Android 与 Windows 桌面使用 [Client_Core](../Client_Core/README.md)，CLI 源码未更改。Android 继续使用原有 Java 接口及本地存储。Windows 工作区 `cargo test --locked --workspace` 报告 67 项通过，另有按需运行的集成测试。fmt、Clippy 和协议检查通过。隔离 MySQL 已验证三端同时在线、桌面续期、登录替换、退出、草稿、机器人、群聊和媒体，桌面加密会话可恢复。
- **服务端**　正式 7444 已部署 [0013 桌面会话](Deployment.md)，原 7443 继续关闭。Linux 30 项测试及三种平台标识的公网 TLS 握手和未授权拒绝检查通过。本轮线上检查没有发送真实邮件。重启主机后需确认服务状态，未改变原有手动启动配置。
- **后续**　优先收集手机试用反馈，复核原生桌面输入和窗口行为。下载构建产物时请确保已拉取 Git LFS 对象。`dist/` 仅在本机可用。

## 功能索引

- [Android 开发与验证](Android.md)包括登录、缓存、草稿恢复、头像与聊天交互。[会话管理与机器人](Dialogs.md)记录归档、按范围删除及回声策略。[协议目录](../Protocol/ripple/v1/)维护线上的 Protobuf 契约。
- [连接说明](Connection.md#websocket-握手约定)允许未来浏览器通过 HTTP 建立 WebSocket，业务仍走 Protobuf RPC。Web 和 iOS 暂不开发，iOS 方向为 Swift + UIKit。

## 待完成

- 旧版 Android 存储写权限、真机长图裁剪与快速收发入场观感待复核。接入外部 AI 前按[机器人说明](Dialogs.md#ripple-bot)处理超时、计费和去重。
- 用隔离账号补测真实超时后手动重试、删除并验证关联缓存失效、长录音和视频草稿重启恢复。尚未实现持久化待发队列。
- 在 PJX110 按 [Android 验收](Android.md#共用资料页) 复核图标时序和快速返回，再检查相机、不同输入法、录音回放和长列表帧耗时。群媒体、群已读、入群审批、音视频通话仍未实现。附件共用容量为 128 MiB，旧附件回收仍需设计。
