# Ripple 服务端

Rust/Tokio 入口默认处理 TLS 1.3、Hello 版本协商和 Ping/Pong。协商成功不代表登录成功。默认模式下其他业务 RPC 返回 `UNSUPPORTED_METHOD`。双账号私聊可选择内存或 [MySQL 8.4 与独立附件目录](../Docs/Database.md)。

## 邮箱登录

[邮箱模式](../Docs/Email.md) 使用 `--email` 参数，提供邮箱验证码注册、密码登录、设备绑定、续期、资料读取、联系人申请、[好友私聊与媒体](../Docs/Email.md#好友私聊与媒体)、群聊和退出。凭据与邮箱加密保存，邮件通过 [腾讯云 SES 发送程序](mail/send_code.py) 投递。此入口不向新账号提供演示聊天数据。服务端重启后 Android 可用原会话继续登录。

首次部署须先按[邮件配置](../Docs/Email.md#在服务器上录入配置)初始化累计计数，再执行离线检查。每个部署共用 100 次发信尝试，调用 SDK 之前记账。跨天和重启保留计数，升级时不要重复初始化。[基础单元](deploy/ripple-email.service)默认仅监听回环地址。对外开放及停用见[部署说明](../Docs/Email.md#公网监听与停用)。

## 代码入口

| 职责 | 实现 |
| --- | --- |
| 启动与配置 | [main](src/main.rs)、[config](src/config.rs)、[application](src/application.rs) 选择服务、加载 TLS、绑定端口并处理停机信号。 |
| 连接管理 | [listener](src/network/listener.rs) 接入连接，[connection_manager](src/network/connection_manager.rs) 限制并发并回收任务。[connection](src/network/connection.rs) 管理单连接收发循环，[transport](src/network/transport.rs) 控制 TLS、读写和关闭期限，[heartbeat](src/network/heartbeat.rs) 处理心跳。 |
| 协议 | Rust 服务端和 CLI 共用 [codec](../Protocol/rust/src/codec.rs)、[frame](../Protocol/rust/src/frame.rs) 和 [envelope](../Protocol/rust/src/envelope.rs)，分别处理编解码、流式收发和包字段一致性检查。 |
| 网关 | [Gateway](src/gateway/gateway.rs) 生成响应。[中间件](src/gateway/middleware.rs) 校验请求号、版本和设备。[分派器](src/gateway/dispatcher.rs) 在 Hello 后创建业务客户端，[上下文](src/gateway/request_context.rs) 随连接销毁。 |
| 登录与会话 | [认证](src/service/auth_service.rs)、[限流](src/service/rate_limiter.rs)、[会话](src/session.rs)、[会话管理](src/session/session_manager.rs)、[令牌轮换](src/session/token_manager.rs)、[在线路由](src/session/online_registry.rs) 各自独立。 |
| 业务与推送 | [客户端请求](src/service/client.rs) 从当前会话取得身份。[私聊](src/service/conversation_service.rs)、[消息](src/service/message_service.rs)、[回执与删除](src/service/receipt_service.rs)、[资料](src/service/profile_service.rs)、[附件](src/service/file_service.rs)、[补拉](src/service/sync_service.rs) 分别处理业务。[实时推送](src/push/push_manager.rs) 和补拉共用[事件可见性检查](src/push/event_router.rs)。 |
| 存储 | [消息仓库](src/repository/message_repository.rs) 的[内存实现](src/repository/memory_messages.rs)和 [MySQL 事务](src/repository/mysql_messages/mutations.rs)共用[逐条回执与删除规则](src/repository/message_state.rs)。[资料仓库](src/repository/profile_repository.rs)保留公开资料和重试摘要。[附件存储](src/repository/durable_files.rs)按块写盘，MySQL 保存进度和发布状态。[连接池](src/repository/database.rs)限制并发。 |

双账号聊天仅在 `--demo` 下装配，支持一个双人私聊。登录态与连接分开维护。业务访问按会话、消息、文件的顺序取得所需的锁，收发网络帧和等待通知时不持锁。消息以发送者和客户端消息 ID 去重，提交成功后向双方在线设备发布进度，乱序和重复通知不会回退游标。

## 演示模式

[共享主机演示](../Docs/HostedDemo.md)已显式启用 `--demo --demo-direct`，无需接收端，不向日志输出验证码。该开关不可与邮箱模式或 Linux 操作员投递一起使用。仅在未启用直接登录的 Linux 演示服务上，才通过 `RIPPLE_DEMO_CODE_DIR` 选择[本机数据报投递](src/demo/operator.rs)。只有管理员在专用目录中开启所选账号的接收端后才签发有效挑战。未设置此变量时保持原本机终端行为。

[启动脚本](../launch_server.cmd) 显式传入 `--demo` 才会启用 [演示配置](src/demo.rs)。[Alice 和 Bob](../Protocol/rust/src/demo.rs) 共用固定测试码，不发邮件。每次登录仍须申请新的挑战，在原连接上于 75 秒内完成验证。每个账号每 5 秒可申请一次，每次最多尝试 3 次。登录后支持会话恢复、私聊收发、附件传输、同步和退出。`--email` 使用独立的随机验证码，拒绝两个演示邮箱。

Windows CLI 登录仅对当前连接有效。Android 登录额外签发两个独立的 32 字节随机令牌，分别用于访问（15 分钟）和刷新（30 天），默认仅保留在当前服务进程内。[会话](src/session.rs) 绑定到 Hello 中的平台和设备 UUID。每个账号的 Android 和 CLI 可同时在线。同平台重新登录会替换旧会话，原连接在下次业务请求时收到 `SESSION_REPLACED` 并断开。

- Android 断线后重新发送 Hello，使用访问令牌调用 `ResumeSession`，成功返回原会话 ID 和账号。访问令牌被拒时可在同一连接调用 `RefreshSession`。
- 刷新成功后会话 ID 不变，两个令牌同时轮换。若响应丢失，在下次轮换前用同一 `operation_id` 和原刷新令牌重试，可取回相同结果。新令牌沿用上一次操作 ID 会收到 `IDEMPOTENCY_MISMATCH`。
- 令牌无效、过期或设备不匹配时返回 `UNAUTHENTICATED`。退出或同平台替换会使原令牌及刷新重试失效。未配置会话持久化时，服务进程重启也会使其失效。

两个账号在预设私聊中可以收发多行文本、图片、音频和圆形视频。每条文本最多 4096 个 UTF-8 字节。允许 LF 换行，拒绝其他控制字符及纯空白消息。默认内存模式最多存放 4096 条消息，满后拒绝新增，重启清空演示状态。MySQL 模式按需分页读取历史。服务端重启后，重新登录或恢复会话即可取回消息和已保存的附件。构建、使用和网络配置见 [联调说明](../Docs/Connection.md)。

### 可选 MySQL 模式

先按 [初始化与启动](../Docs/Database.md#初始化与启动) 在本机独立库依次执行 0001、0002、[0004](migrations/mysql/0004_message_events.sql) 和 [0005](migrations/mysql/0005_demo_profiles.sql)。演示库和邮箱库还需执行 [0006](migrations/mysql/0006_groups.sql) 并配置[群表权限](../Docs/Groups.md)。仅邮箱库再执行 [0007](migrations/mysql/0007_email_contacts.sql) 并配置[联系人权限](../Docs/Email.md#联系人与群聊)，在空邮箱库应用 [0008](migrations/mysql/0008_email_passwords.sql)。最后在两个库分别应用 [0009 群资料](migrations/mysql/0009_group_profiles.sql)。已有私聊库先停服，配对备份数据库及附件目录，只执行尚未应用的迁移。0004 以原副本序号初始化账号事件流，不推断旧消息已读。运行账号需要对原消息和副本表追加 UPDATE 权限，对事件表、删除及资料操作表授予 SELECT、INSERT，对公开资料表授予 SELECT、INSERT、UPDATE。之后不得直接换回忽略删除标记的旧服务端。

由运行环境提供 `RIPPLE_MYSQL_URL`，避免将凭据放进命令行。设置 `RIPPLE_STORAGE=mysql` 后运行 [launch_server.cmd](../launch_server.cmd)，或在 TLS 启动命令后加 `--demo --mysql --media-dir <私有目录>`。如需恢复 Android 演示登录，按[会话说明](../Docs/Email.md) 另行配置 0003 与专用应用密钥。

[本机持久化回归](../tools/check_mysql.py) 使用临时 TLS 服务和合成数据，覆盖并发重试、离线分页、强制重启、未完成上传恢复和附件下载权限。仅用于已初始化的独立空白测试库。

### 公开资料和头像

登录和恢复会话时返回当前资料。`GetProfile` 仅返回本人的完整账号。`FindUser` 按预设的用户 ID 查询公开资料，结果不含登录邮箱。`UpdateProfile` 只允许修改本人昵称和头像，携带 UUIDv4 操作 ID。昵称去掉首尾空白后长度为 1 到 32 个 Unicode 码点，禁止控制字符和指定的双向文本控制符。成功后版本号递增。重复提交相同操作返回当前资料，变更请求内容却复用操作 ID 会返回 `IDEMPOTENCY_MISMATCH`。资料通过查询刷新，暂不推送资料变更。

头像先以 `USER_AVATAR` 用途上传 JPEG 文件，最多 1 MiB，宽高均不超过 2048 像素。发布前检查大小、摘要、JPEG 文件头、尺寸、扫描段和结束标记，未完整解码压缩数据。更新资料时传入本人已完成上传的文件 ID，传入空字节串会移除头像，省略该字段保留现有头像。下载时每块核对来源用户与当前头像引用。头像和聊天附件不能混用。

### 图片、音频和圆形视频

[附件处理器](src/service/file_service.rs) 接受 `CHAT` 用途的聊天附件，每个文件最小 1 字节，最大 16 MiB。图片使用 `image/jpeg`，宽高分别为 1 到 4096 像素，可省略缩略图。音频时长须大于 0 毫秒，支持的 MIME 类型为 `audio/mp4`、`audio/mpeg`、`audio/aac`、`audio/ogg`、`audio/wav`、`audio/flac`、`audio/webm`、`audio/3gpp` 和 `audio/opus`。服务端检查声明的元数据、实际字节数和 SHA-256，不解码聊天媒体。

圆形视频沿用 v1 的 `MessageBody.file`，要求 `FileInfo.name` 为 `round.mp4` 且 `mime_type` 为 `video/mp4`，区分大小写。演示服务拒绝其他普通文件消息。圆形裁剪由客户端负责，下载的文件仍为 MP4。

- 登录后用 `BeginUpload` 声明文件，以 64 KiB 分块顺序调用 `UploadChunk`，最后一块可短于 64 KiB。同一账号重试相同的 `operation_id` 和声明可取回上传进度，也可用 `GetUpload` 查询。原样重发已接收的块不会追加数据。`FinishUpload` 校验成功后返回 `FileInfo`，重试返回同一文件。`CancelUpload` 只能取消本账号未完成的上传。
- 每个账号最多保留 4096 条上传记录，其中最多 4 条未完成。两个账号的上传声明总量上限为 128 MiB，包含已完成的文件。未完成的上传闲置 30 分钟后失效，在下次开始上传时回收。单文件过大返回 `FILE_TOO_LARGE`，容量或记录数达到上限返回 `UNAVAILABLE`。
- `SendMessage` 仅接受本人已完成上传的原始 `FileInfo`。每次 `DownloadChunk` 都检查账号能否查看来源消息、消息是否引用该文件，下载请求长度为 1 到 65536 字节。单独持有文件 ID 无法下载。
- 更新后的 Windows CLI 展示附件消息号和类型，圆形视频标为 `Round video`。输入 `/save <消息号> <新文件路径>` 可保存附件，例如 `/save 2 photo.jpg` 或 `/save 3 clip.mp4`。CLI 按指定路径新建文件，保存前核对 SHA-256，不覆盖已有文件，不自动打开附件。发送新类型的媒体前请更新两端客户端与服务端。

### 实时消息与账号同步

演示聊天的 Hello 必须声明 `supports_message_events = true`。旧客户端无法处理删除和回执，登录前收到 `UNSUPPORTED_VERSION`。演示服务器在 Hello 响应中声明 `supports_message_events` 和 `supports_profiles`。客户端版本为 `0.1.1` 或 `0.1.2` 时启用实时推送，其他已声明支持账号事件的客户端可用 `GetUpdates` 补拉。推送使用 `EVENT → sync`，请求号和方法号均为 0。等待 RPC 响应时也可能收到事件。

每个账号单独分配 `sync_seq`。同一条消息的两个副本可以出现在不同的同步序号。`message_id` 仅标识会话内的消息。订阅从登录边界开始，历史由客户端按各自已提交的连续游标补拉。每次推送前复查会话和可见性。每页最多返回 128 个事件，`through_seq` 是本页实际覆盖的最后序号，空页保持原值。`has_more` 为真时继续拉取。

### 逐条回执与删除

- `ReportDelivered`、`ReportRead` 和 `DeleteMessages` 每次指定同一会话内 1 到 256 个互异的正消息 ID，任一项不合法则整批拒绝。只有接收者可上报回执。服务端保留首次时间，先收到已读则同时补送达。重复上报不追加事件，自己的不同设备共享同一回执。
- 接收者只看自己的 `my_receipt`，作者看到 `author_summary` 并可调用 `ListReaders` 查询已读名单。私聊最多一位接收者。回执变更写入仍可见该消息的各账号事件流。消息与回执重放均投影当前状态，不能用同步游标计算未读数。
- 删除时传入独立的 UUIDv4 操作 ID。默认仅删除当前账号在服务器保存的副本，所有设备同步生效。作者可设 `for_everyone = true` 撤回自己的消息。重复相同操作返回首次确认的消息号，复用该操作 ID 但改变参数会返回 `IDEMPOTENCY_MISMATCH`。内存模式最多记住 16384 个不同删除操作。
- 删除后，旧消息事件投影为 `MessagesDeleted`，旧回执事件投影为 `Suppressed`。已隐藏的消息不能再上报回执、查询已读名单或授权下载。最后一个副本失效时清除正文，只保留用于识别发送重试的摘要和元数据。附件仍可被其他消息引用，目前未自动清理已发布的无引用文件。已导出的副本和已有备份不随此操作删除。

## 连接联调

已有可执行文件时，在终端指定监听地址、PEM 证书链和私钥路径。

```text
ripple-server --bind 127.0.0.1:7443 --cert server.pem --key server.key
```

回环地址仅供本机使用。局域网调试时将监听地址改为主机的局域网 IP，证书的 IP SAN 需包含客户端实际连接的地址。证书链从服务器证书开始排列，私钥文件由系统权限保护并放在仓库外。连接使用共享 [TLS 配置](../Protocol/rust/src/tls.rs) 与 [帧定义](../Docs/Protocol.md)。

客户端首帧必须是 Hello，设备 ID 使用 16 字节 UUIDv4。服务端检查平台、客户端版本和支持的协议版本，返回 v1、1 MiB 帧上限、服务器时间与 30 秒心跳间隔。随后 Ping 返回同一请求号的 Pong。单个连接内请求号可乱序，不能重复。

最多同时处理 256 个连接，含尚未完成握手的连接。TLS 握手和首帧共用 10 秒，后续读取完整帧限 90 秒，单次写入限 15 秒。每个连接在第 65,536 个不同请求号响应完成后关闭。Ctrl+C 或 Unix SIGTERM 停止接入，最多等待 5 秒回收连接。

## 验证范围

[回执与删除测试](src/service/tests/receipts.rs)覆盖跳读、重复上报、并发回执、整批回滚、两端不同步序号、历史重放和删除后重试。[资料测试](src/service/tests/profiles.rs)覆盖公开资料与账号隔离及更新幂等性。[附件测试](src/service/tests/transfer.rs)也验证逐块撤销、头像大小与用途、资料更换后的下载权限。

[分派测试](src/gateway/tests.rs) 覆盖两个平台的协商、推送版本限制、无效设备、版本不兼容、重复请求、未知方法及业务访问限制。[演示测试](src/service/tests.rs) 覆盖验证码、设备绑定、跨平台共存、访问与刷新过期、刷新重试、替换、退出、按序推送及权限复查。[路由测试](src/service/tests/routing.rs) 覆盖双端并发重发、离线历史与实时推送的交界及自定义账号 ID。[附件测试](src/service/tests/transfer.rs) 覆盖断点续传、幂等重试、上传限制、摘要不符、消息鉴权与下载。[连接测试](src/network/connection.rs) 覆盖半帧超时和停止信号。[CLI 测试](../Client_Windows/src/demo/tests.rs) 覆盖推送与响应交错、半帧、去重、补拉、摘要校验与文件防覆盖。

Windows 上已有 `target/release` 下两个可执行文件时，可以在仓库根目录执行 [本机附件联调脚本](../Client_Windows/tests/check_media.py)。需要兼容的 Python `protobuf` 与 `protoc`，优先使用 `.local/native-deps/bin/protoc.exe`，也可使用 PATH 中的编译器。使用不含私人内容的测试字节可覆盖三种附件的传输和存盘，不验证媒体解码或播放。也可传入自备 JPEG 和 PCM WAV 样本，两个文件各自大于 64 KiB 且不超过 16 MiB，按图片实际宽高传参。加 `--round-video` 可补测圆形视频的字节传输。

```text
py -3 -B Client_Windows/tests/check_media.py --transport-only
py -3 -B Client_Windows/tests/check_media.py photo.jpg 1920 1200 sample.wav
```

脚本使用临时目录、回环地址和独立端口，通过 TLS 模拟 Android 协议客户端，验证多块上传、重连续传、推送、CLI 保存和后续文本收发。真机互通及并发压测需单独执行。
