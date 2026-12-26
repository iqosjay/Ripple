# Ripple Rust 通信核心

`ripple-client-core` 供 Android 原生桥接层和 Windows 桌面工作线程使用。CLI 保留独立实现。平台只把网络操作交给核心，界面、凭据持久化、缓存、后台任务与通知由各自客户端管理。

## 调用约定

- 用 `Client::open` 传入 IP、端口、可信 CA、设备 UUID 和平台。每个连接由一个工作线程持有，界面线程不执行阻塞 RPC。跨线程唤醒使用 `Signal`。
- [transport.rs](src/transport.rs) 负责 TLS、四字节大端长度帧、读写和等待。等待被本地操作唤醒后，继续在同一连接处理后续请求。半帧不能交给 Protobuf 解码。
- [auth.rs](src/auth.rs)、[chat.rs](src/chat.rs) 和 [media.rs](src/media.rs) 封装鉴权、聊天和附件。平台在已有操作重试时沿用同一个操作标识。临时连接故障不能清除会话。草稿同步、已读状态和历史同步进度具有不同语义，参见[会话约定](../Docs/Dialogs.md)。
- 服务端推送只用于提示有变更。`await_updates` 等待更新，`poll` 发送带游标的 GetUpdates 请求，当前仅接受空事件列表。实际内容由会话和历史接口同步。不能仅凭收到提示就推进游标。
- 新增协议应先更新 [Protobuf 契约](../Protocol/ripple/v1/)，再核对平台适配、服务端实现、错误映射和测试。Android 桥接入口见 [lib_core](../Client_Android/lib_core/README.md)，桌面接入见 [Client_Windows](../Client_Windows/README.md)。

## 验证

使用已配置 `PROTOC` 的 Rust 环境。核心单测运行 `cargo test --locked -p ripple-client-core`。Android 宿主桥接测试还需 JDK 和可加载的 JVM。

Windows 的 `py -3 tools/check_desktop.py` 启动隔离服务和本地邮件替身，检查三个登录位置以及桌面存储与同步。先准备 `target/release` 下的服务程序和空的本地测试库，按[部署说明](../Docs/Deployment.md)应用到 0013。`RIPPLE_MYSQL_URL` 仅指向 `127.0.0.1` 上带显式端口、名称以 `_test` 结尾的专用库。不要把测试连接串写入版本库。
