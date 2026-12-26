# 涟音 Ripple · 开发交接

## 2026-12-26 · dev · MD3、Rust 通信与 Windows 桌面

- **分支**　GitHub `dev_m2` 已备份 MD2 版 `ee4bf13`，核对远端指针和 LFS 对象。`dev` 的 [Builds](../Builds/) 通过 Git LFS 分发四架构 Android 安装包、桌面便携包和服务端。既有 CLI 程序保持不变。
- **Android**　[设计约定与验收](Design.md)和 `AGENTS.md` 已收录四项偏好及原句。标准 MD3 外观页取代旧编辑器，提供五套完整色彩方案、明暗模式和可选壁纸配色。默认取自 Logo 紫，取消任意调色。主页从 840 dp 起列表和详情并排，从 1200 dp 起增加导航栏。侧栏、聊天及多选行为见[会话管理](Dialogs.md)。
- **语言**　[最新版 APK](../Builds/Android/Ripple.apk) 的语言选择页和设置摘要固定显示 English、简体中文、繁體中文、日本語、한국어。跟随系统仍本地化。已验证编译后的资源和 127 项测试。语言调整在上次真机安装之后，尚未再次覆盖。
- **安装**　四架构 Release `dist/Ripple-20261226-md3-Android-release.apk` 已覆盖安装至 PJX110，保留应用数据，安装包 SHA-256 与设备一致。本轮最终包包含 Rust 适配层草稿和隐藏标记修复，替代首轮 MD3 包。[验证记录](Android.md#md3-与-rust-的验证范围)列出各项检查和适用范围。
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
