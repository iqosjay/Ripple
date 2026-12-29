# Ripple Rust 通信核心

`ripple-client-core` 供 Android 原生桥接层、Windows 和 Linux 的桌面端及 CLI 使用。五端共用 TLS、握手、心跳、鉴权、请求匹配与事件接收。平台只把网络操作交给核心，界面、凭据持久化、缓存、后台任务与通知由各自客户端管理。

[Web 客户端](../Client_Web/)独立实现浏览器端会话与编解码，使用相同的 RL Layer 2 契约和私聊文字加密格式。HTTPS 页面 `/ripple/web/` 通过同源 WSS 连接 `/ripple/web/rpc`，官网反代配置复用 Rust 服务的 TLS 7444 端口。原生端仍用四字节长度头，五个原生安装包无需变动。两种传输的边界见[浏览器连接](../Docs/Protocol.md#浏览器连接)。

## 调用约定

- CLI 在已有的 Tokio 运行时中调用 [AsyncClient::open](src/async_client.rs)，按编译目标使用 `WindowsCli` 或 `LinuxCli` 身份。终端输入与 `receive_event` 并发等待，操作期间插入的收件箱和群组提示由核心分别合并，交互层在安全时机刷新。
- Android 和两个桌面端用 `Client::open` 传入 IP、端口、可信 CA、设备 UUID 和平台。每个连接由一个工作线程持有，界面线程不执行阻塞 RPC。跨线程唤醒使用 `Signal`。阻塞接口复用同一个异步客户端实现。Linux 桌面使用 `LinuxDesktop`，与 `LinuxCli` 独立登录。
- 只有测试依赖启用 `test-transport`，它使用 Tokio 内存双工流模拟对端。发布版连接始终验证 TLS 证书。
- [transport.rs](src/transport.rs) 负责 TLS、四字节大端长度帧、读写和等待。等待被本地操作唤醒后，继续在同一连接处理后续请求。半帧不能交给 RL 解码。
- [auth.rs](src/auth.rs)、[chat.rs](src/chat.rs) 和 [media.rs](src/media.rs) 封装鉴权、聊天和附件。平台在已有操作重试时沿用同一个操作标识。临时连接故障不能清除会话。草稿同步、已读状态和历史同步进度具有不同语义，参见[会话约定](../Docs/Dialogs.md)。
- 服务端推送只用于提示有变更。`await_updates` 等待更新，`poll` 发送带游标的 GetUpdates 请求，当前仅接受空事件列表。实际内容由会话和历史接口同步。不能仅凭收到提示就推进游标。
- `take_profile_changes()` 返回本连接积累的资料变化。相同用户只保留最高版本，超过 256 个用户或收到权限变更时，清空明细并要求全量复核。处理一次唤醒后检查通话、会话、群和资料四类事件，不假设它们按固定顺序到达。退出时清除全部待处理提示。
- `update_profile` 最后一项是可选性别。未修改传 `None`，清空传 `Some("")`。所有重试沿用同一个操作 ID 和原始补丁。
- 新增协议应先更新 [RL 契约](../Protocol/ripple/v1/)，再核对平台适配、服务端实现、错误映射和测试。Android 桥接入口见 [lib_core](../Client_Android/lib_core/README.md)，桌面接入见 [Windows](../Client_Windows/README.md) 和 [Linux](../Client_Linux/desktop/)。

## 真人私聊

[支持的六种平台](../Protocol/rust/src/lib.rs)中，Web 使用独立的平台编号 6。每个账号同时最多保留五个可续期的登录会话，同一平台重新登录会替换原会话。名额已满时，新增平台的密码登录返回 `permission_denied`（103），核心映射为 `Status::PermissionDenied`。用户需先联网退出一个平台或等刷新令牌到期。本人草稿最多封装 5 份密钥，好友消息最多封装 10 份。

[private.rs](src/private.rs) 在公共 RPC 接口处理[多设备私聊](../Docs/PrivateChats.md)和本人草稿。各平台将 `device_secret()` 与会话一起保存在受保护的本地存储中，恢复或续期连接前先调用 `set_device_secret()`。设备私钥不进入 RL 请求。退出登录会销毁当前会话和密钥缓存。服务端生成的通话记录属于可见元数据，用户消息不能冒充通话记录。

## 验证

Cargo 自动构建仓库内的 RL 编译器。核心单测运行 `cargo test --locked -p ripple-client-core`。Android 宿主桥接测试还需 JDK 和可加载的 JVM。

Windows 下用 `py -3 -B tools/check_desktop.py --mysql-bin <MySQL-8.4-bin> --binaries target/release` 启动隔离服务、临时库和本地邮件替身。先构建 `ripple-server.exe`、`ripple-cli.exe` 和 `rlc.exe`。套件用真实 Windows CLI、Windows 桌面工作线程和五种原生平台连接验证会话隔离、跨平台凭据拒绝与草稿同步，结束后销毁测试库。[私聊联调](../tools/check_private.py)另用 Rust 模拟 Web 登录，验证最后一个名额的并发竞争、退出后重新登录、五端会话恢复和密钥封装。完整联调入口为 [check_rl.py](../tools/check_rl.py)。
