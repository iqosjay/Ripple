# Ripple v1 架构与开发顺序

本页描述目标架构。实现进度以 [开发交接](Handoff.md) 为准，字段以 [RL 契约](../Protocol/ripple/v1/) 为准。

[iOS 技术调研](iOS.md)已确认未来采用 Swift + UIKit。当前未启动 iOS 开发。

## 组件

| 组件 | 责任与边界 |
| --- | --- |
| Android `app` | 标准 Material 3、Kotlin 布局、虚拟页面及 Presenter。只向核心提交操作、消费状态。登录页使用[内置地址与 CA](Android.md#调试入口与会话边界)，保留自定义配置和已登录会话。调试页可设置服务器 IP 与端口。 |
| [Client_Core](../Client_Core/) | 五个原生客户端的 Rust 共享通信层，使用 ripple-wire 编解码和 TLS 配置，按连接管理 RPC、凭证、通知、同步和附件。 |
| [Android `lib_core`](../Client_Android/lib_core/README.md) | 保留 Java 接口，Rust 直接导出 JNI，负责通信、会话控制、调试密码校验与本地数据库访问。官方 SQLite C 源码随 Rust 核心编入同一个 `libripple.so`。 |
| [Windows 桌面](../Client_Windows/) | Win32 原生编辑框和窗口、Direct2D / DirectWrite 绘制，独立工作线程访问共享核心。 |
| [Linux 桌面](../Client_Linux/desktop/) | GTK 界面通过子进程管道访问 Rust 通信核心。使用独立的平台 5、会话目录和密钥，可与 Linux CLI 同时登录。 |
| [Windows CLI](../Client_CLI/) 与 [Linux CLI](../Client_Linux/) | 共用 Rust 异步通信核心和终端界面，分别管理会话保护与附件交互。`probe` 检查连接，`login` 提供邮箱登录和好友私聊，`ripple-email` 用于独立分发。 |
| [Web 客户端](../Client_Web/) | JavaScript 使用 `rlc` 导出的定义编解码，浏览器端管理会话与好友文字加密。首版支持已有账号登录、会话列表、文字私聊与群聊、Bot、已读和输入状态。 |
| Rust 服务端 | Tokio 在同一 TLS 端口接收原生帧和经回环代理转发的 WebSocket 请求，共用 RL 分派与鉴权。按账号和平台维护在线路由，提交业务事务、通知在线会话、提供历史分页。 |
| MySQL 8.4 | 保存账号、会话、资料、联系人、私聊、回执、授权副本、群成员期、群消息与附件元数据。 |
| 文件存储 | 首版使用独立目录和服务端生成的对象键，抽象为写块、完成、读区间、删除接口。不得将上传文件名作为路径。 |
| WebRTC / FFmpeg | 仅一对一。信令经 Ripple RPC，媒体走 WebRTC，FFmpeg 负责本地话筒电平计算。[通话](Calls.md)信令状态保留在内存，结束后将通话结果与接通时长写入双方的消息历史。 |

### 数据流

1. 真人私聊先在本机加密保存原始密封请求，再调用 `sendMessage`。回包丢失时用原会话和客户端消息 ID 调用 `getSendStatus` 查询。
2. 服务端按当前会话判断用户身份，校验参数和目标权限。[InnoDB 队列](Database.md#真人私聊投递队列)提交后可以返回 `ACCEPTED`。消息、收件范围和账号事件一起提交后才进入 `SENT`。
3. 每台设备按自己的账号游标调用 `getUpdates`，在本地同一事务中应用事件并推进游标。推送与响应可能乱序，客户端按稳定业务键合并。
4. 同一接收用户的任一设备保存成功即可回送达。实际阅读时回传明确的消息集合。群内只向作者开放逐条已读统计。
5. 大文件单独分块并校验，聊天消息只引用已完成的文件。服务重启后从数据库和文件存储恢复，在线路由重新注册。

### 模块组织

根目录 [Cargo 工作区](../Cargo.toml) 包含 ripple-wire、ripple-server、ripple-cli、ripple-client-core、ripple-android、ripple-desktop 和 ripple-desktop-linux。服务端为单进程，具体文件见[服务端代码入口](../Server/README.md)。`application` 组装服务，`network` 管理 Tokio 网络任务，`gateway` 负责协商和分派，`session` 管理同平台登录，`service` 处理业务，`repository` 访问 [MySQL 与附件目录](Database.md)。

[六个平台可同时登录](Protocol.md#平台与登录名额)，每个平台保留一个会话。登录后订阅变更通知。客户端在前台、重连或收到通知时按账号刷新列表和授权历史。连接断开结束收发任务，未注销的设备可以恢复会话。邮件用于注册与重设密码。

网页版在 Cargo 工作区之外[单独构建](../Client_Web/build.mjs)。HTTPS 站点在 `/ripple/web/` 提供静态文件，`/ripple/web/rpc` 的 [WebSocket 升级](Connection.md#websocket-握手约定)由同机反向代理经 TLS 转发给 Rust。官网方案复用 7444 端口，网页、原生客户端与服务端均使用新的 RL Layer 1 基线。

原生通信核心每条连接使用单线程 Tokio 运行时。Android 的 Mio 使用 epoll 边缘触发，Windows 使用系统异步网络后端。前台操作通过 `Signal` 中断空闲等待，解析器保留半帧偏移和首字节后的截止时间。RPC 收发共用一个 15 秒期限，连接内的推送合并成刷新标记。文件按 64 KiB 分块，重试复用操作 ID。Android 的 [SQLite 适配器](../Client_Android/lib_core/rust/src/jni_sqlite.rs) 按线程管理数据库和语句句柄。参阅 [Android 接入](Android.md)。

## 共享主机试运行建议

按 4 核、4 GiB 级别的共享主机规划，先保证原有业务可用。以下是试运行建议，尚未部署或压测。

1. 保留单进程 Tokio 服务，连接数、待发送队列和并发上传都设置上限。先验证私聊持久化、重复提交去重、断线补拉和重启恢复。
2. 使用 [MySQL 8.4 迁移](../Server/migrations/mysql/)，独立建库并使用低权限账号。当前连接池上限为 4。上线前需核验数据库和附件的联合备份、恢复以及业务负载下的资源占用。
3. 附件按块写入独立存储，限制总容量并预留系统和数据库空间。容量不足时拒绝新上传，保留已提交的历史。先核实公网带宽和流量配额，再评估对象存储、通话中继和转码。暂缓引入独立缓存、外部消息中间件和多节点部署。
4. [连接管理器](../Server/src/network/connection_manager.rs) 当前最多接纳 256 条连接，包含 TLS 握手。调整上限后，在隔离环境使用独立测试账号分档模拟 100、250、500、1,000 条连接，再检查 1,000 人双端同时在线的 2,000 条连接及集中重连。分别记录空闲、消息收发和附件传输时的可用内存、出站带宽、投递延迟分位数和错误率。共享主机试运行时建议至少为系统及其他业务留出 1 GiB 可用内存，原有服务延迟显著上升时停止扩量。

## 推荐联调顺序

| 阶段 | 完成条件 |
| --- | --- |
| 连接 | TLS 1.3 证书校验成功，Rust 解析 Ping 向量，Hello 版本一致。断线重连无重复请求回调。 |
| 邮箱登录 | [独立邮箱服务](Email.md#独立服务与上线检查)在 7444 使用 RegistrationCode → Register → PasswordLogin，原验证码登录入口已停用。已验证本机邮件替身和云端握手。待真机验证邮箱注册、登录、冷启动恢复、同平台替换和主动退出。 |
| 账号 | 利用隔离的邮件桩注册两个测试账号，验证登录、恢复、替换和退出。 |
| 私聊 | 两个测试账号互为联系人。发送成功后服务端重启，收件人上线可取回原文。重复提交只产生一条记录。 |
| 多端与群聊 | Android、两个桌面端与两种 CLI 游标独立，按成员期过滤，跳读、删除、旧游标重置均符合 [同步规则](Synchronization.md)。 |
| 附件与通话 | 中断续传后摘要一致，越权下载被拒，两个设备争抢接听时只有一个成功。 |

本机调试默认设备和服务器在同一局域网。无需 USB 或 adb 端口转发。不得为了连通测试关闭 TLS 校验。
