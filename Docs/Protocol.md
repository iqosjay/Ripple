# Ripple v1 通信协议

契约入口是 [frame.rl](../Protocol/ripple/v1/frame.rl)，编译器和二进制格式详见 [Ripple Language](../Language/README.md)。目录 `v1` 表示协议家族，服务端和六端客户端统一使用 [RL Layer 1](../Protocol/ripple/v1/common.rl)。本次重建了基线，旧客户端和旧库不兼容，连接时不协商降级。五个原生客户端与服务端共用 Rust 协议定义和编解码器。Web 在[构建时](../Client_Web/build.mjs)读取 `rlc compile` 导出的类型和层号，交给[浏览器编解码器](../Client_Web/public/wire.js)使用。JSON 只用于生成定义，线上 RPC 仍为二进制 RL。

## 私聊动态

[activity.rl](../Protocol/ripple/v1/activity.rl) 和 [frame.rl](../Protocol/ripple/v1/frame.rl) 在本次 Layer 1 基线中定义了私聊动态方法、空响应和事件。网关在首包绑定连接层号。[设备授权](#设备授权-rpc)和消息投递也在同一层提供。

- 已登录用户调用 `setChatAction(peer_id, action)`，其中 `peer_id` 是对方账号。仅允许真人好友，0 为停止、1 为输入、2 为录音、3 为录像。4 为 Bot 思考，仅服务端可生成。状态不携带输入文字、音视频或草稿。
- 接收方收到 `event.chatAction(peer_id, action, ttl_ms)`，此处 `peer_id` 是状态来源。接收端以单调时钟计算剩余时间，停止事件的时长为 0。真人状态最多 6 秒，发送消息、主动停止、断线均清除对应连接的状态，多端取仍然有效的最新状态。
- 真人状态仅在内存中合并，不创建聊天记录、未读、回执或同步游标。Bot 按已获同意且尚未结束的 AI 任务推送思考状态，重连时按原任务剩余时长恢复，最长 115 秒。本地指令和附件回声不触发。详见[动态联调](../tools/check_actions.py)。

## 真人私聊与通话记录

Layer 1 在 [message.rl](../Protocol/ripple/v1/message.rl) 定义 `publishDeviceKey`、`getDeviceKeys` 和 `messageBodyContent.sealed`。真人私聊的消息和附件必须采用[加密格式](PrivateChats.md)，客户端不能提交普通正文或自行生成通话记录。服务器按 [call.rl](../Protocol/ripple/v1/call.rl) 生成 `CallRecord`，在双方历史和会话摘要中展示[通话结果](Calls.md#通话记录)。可信设备同步沿用原始消息格式，在数据库中单独保存申请和附加的密钥封装。

### 真人私聊的受理与结果查询

- [sendMessage](../Protocol/ripple/v1/message.rl) 的 `flags.1` 为 `allow_pending`。原生端和网页端在持久保存真人私聊的密封请求后启用它。群聊、Bot 和通话记录沿用各自原有流程。
- `SendMessageResponse` 回传 `client_message_id`、`state` 和 `failure`。`ACCEPTED` 表示入队事务已提交，`key` 缺省且 `created_at = 0`。只有 `SENT` 携带正式消息键和服务器时间。`FAILED` 为终态，带错误码，不生成消息。
- `getSendStatus(conversation_id, client_message_id)` 只返回当前账号原操作的状态。`NOT_FOUND` 只供查询使用。传输中断后，尚未确认受理且查无记录的请求可原样重交。已收到 `ACCEPTED` 的操作不得换密文或当成新消息发送。已撤回消息可能仍查到 `SENT`，客户端须按正式消息键核对本机删除记录。
- [getUpdates](../Protocol/ripple/v1/sync.rl) 使用独立的账号序号和设备游标。列表修订号、发送结果和已读上报均不能替代同步进度。详见[同步与删除](Synchronization.md)和[消息投递](MessageDelivery.md)。

## 邮箱重设密码

Layer 1 的 [auth.rl](../Protocol/ripple/v1/auth.rl) 增加两个独立 RPC。未登录连接先用 `passwordResetCode` 申请验证码，再通过 `resetPassword` 提交邮箱、挑战 ID、验证码和新密码。两步各有自己的操作 ID。申请成功只代表请求已受理。重设成功返回空的 `ResetPasswordResponse`，原会话收到 `sessionRevoked` 后需重新认证。注册挑战与重设挑战不能互换。见[验证与限流规则](Email.md#重设密码)。

## 公开资料与查找

[User](../Protocol/ripple/v1/user.rl) 的 `bio` 是公开单行个签，最多 140 个 Unicode 码点，拒绝控制字符、行分隔符和双向文字控制符。服务端去掉首尾空白后保存，空字符串表示未设置。`UpdateProfileRequest.bio` 有独立存在性，省略保留原值，传空串清除。个签与昵称、头像共用记录版本和操作 ID。读者可以是未加好友的已登录用户。

`User.gender` 是自由填写的公开单行字符串，最多 32 个 Unicode 标量值，未设置为 `""`。按原始输入校验并计算摘要，存储时去掉首尾空白。补丁 bit 3 省略保留，空串清除，bit 2 继续用于个签。四项全部省略为无效请求。资料及补丁 ID 分别为 `fd531b53`、`2130ed9e`，见[字节样例](RLFieldSince.md)。

资料修改产生独立的 `Event.profileChanged`，仅带用户 ID、资料版本。关系变化发送无载荷的 `Event.profileAccessChanged`，终端重新核对可见资料。精确查找不会创建长期订阅。详见[权限和去重](Database.md#公开资料与重试)。

`FindUserRequest.query` 二选一，`userId` 或 `email` 构造器。邮箱复用登录时的规范化与精确索引，结果只包含公开 User。查询不自动建立关系，后续申请仍传用户 ID。详见[查询限制与隐私](Email.md#按用户-id-或邮箱查找与申请)。

## 数据帧

### 原生连接

TCP 建立后先做 TLS 1.3 握手。TLS 解密后的流按下列格式连续解析，一条 TLS 记录可以包含多个帧，也可以只含半帧。

| 偏移 | 长度 | 内容 |
| --- | --- | --- |
| 0 | 4 | 无符号大端整数 N，仅计后续 Frame 序列化后的字节数 |
| 4 | N | 一条 [Frame](../Protocol/ripple/v1/frame.rl)，从小端构造器 ID 开始，含请求号和数据包 |

逐字节累积头部，检查 `1 <= N <= 1,048,576` 后再申请空间。收满 N 字节才解析，余下数据继续处理下一帧。长度非法、截断后连接关闭或不可解析的数据不可继续拼接至新连接。写端维护发送偏移。帧长度与 TLS 开销无关。

Ping 的请求号为 1 时，依次写入大端长度 20、`frame` ID、8 字节小端请求号、`packet.ping` ID 和空 `ping` 构造器的 ID。以下是完整的 24 字节测试向量。

```text
00 00 00 14 | 60 75 c6 99 | 01 00 00 00 00 00 00 00 | 87 5c 7e 30 | 05 70 e3 e4
```

[Rust 编解码器](../Protocol/rust/src/codec.rs) 实现帧边界与载荷校验。[服务端帧读写](../Protocol/rust/src/frame.rs) 保留完整帧读取任务。原生客户端通过[共享传输层](../Client_Core/src/transport.rs) 在连接中保存读偏移和首字节起算的期限。半帧期间可以独立发送，唤醒空闲等待不会重置已读取的内容。客户端核对初始化结果中的层号，不匹配时终止连接。

### 浏览器连接

1. 浏览器通过 HTTPS 加载 `/ripple/web/`，由 [rpc.js](../Client_Web/public/rpc.js) 连接同源 `wss://<站点主机>/ripple/web/rpc`，指定子协议 `ripple.rl`。官网配置由 Nginx 把升级请求通过 TLS 转发到 `127.0.0.1:7444`。本机联调用[开发代理](../Client_Web/gateway.mjs)和隔离端口。
2. [服务端入口](../Server/src/network/connection.rs)在同一 TLS 监听端口区分原生长度头和 HTTP Upgrade。设置 `RIPPLE_WEB_ORIGIN` 后才启用 WebSocket，值为完整的 HTTPS 源，只含协议、主机和可选端口。[升级处理](../Server/src/network/websocket.rs)仅接受回环代理，核对路径、`Origin`、`Host` 与子协议。代理需覆盖 `X-Real-IP`，供服务端按来源限流。
3. 每条 WebSocket 二进制消息携带一个完整的 RL `Frame`，最大 1 MiB，从构造器 ID 开始，省去原生连接的四字节长度头。上面示例的 Ping 在 WSS 中只传后 20 字节。文本消息、拼接多个 Frame 或追加尾随数据都会导致连接关闭。WebSocket 控制帧不能代替 RL 心跳。
4. 首条 RL 消息仍是 `invokeWithLayer(1, hello)`，WSS 的设备平台必须是 `web`。TLS 握手、升级和首个完整 RL 帧共用 10 秒期限。两种连接共用业务分派、鉴权和事件处理。浏览器在恢复登录或续期后重新订阅联系人和群列表，刷新当前会话历史。

### 平台与登录名额

[平台编号](../Protocol/ripple/v1/common.rl)为 Android 1、Windows CLI 2、Windows 桌面 3、Linux CLI 4、Linux 桌面 5、Web 6。账号在每个平台保留一个会话。登录事务锁定该账号的登录限频行并复核密码，同平台登录原子替换，其他平台不受影响。设备 UUID 相同也不能跨平台复用凭据。关闭网页会保留登录，密码重置撤销全部会话。

### 设备授权 RPC

[message.rl](../Protocol/ripple/v1/message.rl) 在当前基线定义六个设备授权方法。所有方法都要求已登录且已登记设备公钥，收件箱事件只提示客户端重新读取状态。

- `securityCenter` 返回本账号有效设备，以及当前会话参与的申请。状态 1 待核对、2 传输中、3 完成、4 拒绝或取消、5 已失效。
- `requestHistory` 由目标端指定源公钥和随机申请 ID。仅源端可以通过 `reviewHistory` 授权。双方均可终止。
- `historyBatch` 和 `submitHistory` 由已同意的源端分批执行。服务端保存进度，即使本批无可授权消息也提交游标。重新连接后不得仅凭服务端的传输状态恢复导出。
- `historyGrants` 按消息键批量读取当前会话的封装，每次最多 128 个。详见[私聊说明](PrivateChats.md)。

## 分派规则

- 首帧的 packet 必须为 `invokeWithLayer`，携带客户端层号和 `hello`。握手校验设备 ID、平台及客户端版本。层号不是 1 时返回 UNSUPPORTED_VERSION 并关闭连接。每条连接只初始化一次，重新连接时再次声明。`helloResponse.layer` 确认所用层。协商值不能提高本地帧上限。
- 第 1 层的[紧凑编码](RLEncoding.md)用于回执汇总、分页、同步、群计数、会话与握手能力。帧长可以是任意合法字节数，不补齐整帧。会话状态位直接表示开关，补丁仍用存在位和显式 Bool。
- `frame` 由请求号和具体数据包组成。服务端事件使用请求号 0，其余都使用非零请求号。客户端一次请求使用唯一编号。业务重试使用新请求号，保留同一操作 ID。响应及 Pong 必须匹配请求号。
- `packet.request` 中直接读取函数构造器。`packet.response` 读取函数返回类型的构造器或统一的 `Error`。调用方在分派前验证响应是否属于当前函数。未知构造器、非法 flags、截断、尾随数据和方向不符都会被拒绝。已知但服务未开放的请求返回 UNSUPPORTED_METHOD。
- `packet.event` 载荷由 `Event` 的构造器确定。可补发的账号事件走 SyncEvent，设备会话失效与通话信令独立推送。

- `HelloResponse.supports_group_profiles` 声明支持[群资料](Groups.md)。[CreateGroupRequest](../Protocol/ripple/v1/group.rl) 增加 `description` 和 `avatar_jpeg`。`Group.description` 随列表返回，`Group.avatar_file_id` 由服务端分配。创建请求中的 `avatar_file_id` 必须留空。群头像最多 256 KiB，成员按需设置 `GetGroupRequest.include_avatar` 读取 `GetGroupResponse.avatar_jpeg`。
- 仅在群成员鉴权通过后，`ListMembers` 通过现有 `GroupMember.user` 返回公开资料及当前头像文件描述，客户端按需获取缩略图。群成员资料没有邮箱、个人备注或图片字节。
- 建群省略 `join_policy` 时默认审批。群主通过 `UpdateGroup` 部分更新群名、头像和审批开关。省略字段表示保留，显式空字节头像表示移除。`JoinGroup` 返回申请状态，待审期间没有成员权限。群主使用 `ListJoinApplications` 及 `DecideJoin`，后者需要群号、申请 ID 和显式的是否同意。
- `event.groupListChanged` 使用独立构造器，消息体为空。仅当客户端通过 `ListGroupsRequest.watch_changes` 订阅时推送，重新登录、恢复会话和重连后重新订阅。`ListGroupsResponse.watching` 确认订阅，`muted_group_ids` 列出当前批次的个人静音群号。通知不带账号序号，合并后读取群列表并按版本检查历史。详见[群聊同步](Groups.md)。
- [错误码](../Protocol/ripple/v1/error.rl) 是机器可读的稳定值。只有可重试错误或连接中断可自动重试，遵守 `retry_after_ms`。客户端将错误码映射至本地化文案。业务权限不足不能触发清空登录态。

### 邮箱私聊

- 第 1 层的 `ChatMessage.my_receipt` 省略 `key`，只使用所属消息的 `key`。服务端发送前核对两个标识一致，客户端校验父消息、会话、收件人和回执类型。私聊和群聊的历史、会话预览、同步与推送遵循同一规则。独立的 `ReportRead`、`ReportDelivered` 与回执事件始终携带完整标识。
- [ListContactsRequest.watch_changes](../Protocol/ripple/v1/contact.rl) 订阅联系人和好友私聊变动。重新绑定会话后重新订阅。`event.inboxChanged` 是不含业务数据的合并通知。收到后刷新联系人和会话，需要时再取历史。
- [Conversation](../Protocol/ripple/v1/conversation.rl) 的 `revision` 表示本人视角的最新变更序号。`last_message` 是最近可见消息的预览，媒体按类型给出图标。会话列表最多 129 项，包含机器人。已读按实际可见消息 ID 单独上报。
- [SyncDialogs](Dialogs.md#syncdialogs) 按账号读写文字草稿、置顶、免打扰、归档和列表删除位置。变更由本人收件箱事件唤醒，修订号与消息进度独立。
- [GetHistoryRequest](../Protocol/ripple/v1/message.rl) 的 `include_media` 让私聊和群聊取得真实的附件描述，默认只返回文字和类型图标。历史按会话内消息 ID 升序返回，每次最多 64 条，向前分页使用与账号和会话绑定的 20 字节游标。
- 私聊和群聊共用分块上传和下载 RPC。发送时校验上传者及附件用途。下载时按会话、消息号和文件标识逐块鉴权，群聊还要求当前在群并且关联消息位于本人某段成员期内。客户端校验完整文件摘要。删除和撤回仅支持私聊。群聊也使用 `ReportRead`，每批 1 至 64 个互异消息 ID。作者读取 `author_summary`，其他成员读取 `my_receipt`。群列表的 `unread_count` 与群主可见的 `pending_count` 分开计算。群聊暂未开放已读名单。

### 资料与阅读位置

- `HelloResponse.supports_profiles` 声明支持正式账号资料。`User.revision` 标识资料版本。`UpdateProfile` 只允许修改本人，写入和重试使用同一操作 ID。新头像必须引用本人上传的合法 JPEG，最大 1 MiB。已登录用户仅能按资料 ID 读取当前头像。
- `GetHistoryRequest.seek` 在 `around_message_id`（定位）与 `after_message_id`（向后翻页）中选一。向前翻页沿用原游标。`GetHistoryResponse.has_newer` 表示还有后续可见消息。每一页都受好友关系或群成员可见区间限制。用户滚动位置和逐条已读分开处理。

## RPC 目录

完整的函数和 ID 可通过 `rlc ids Protocol/ripple/v1` 查看。每个方法的返回类型在对应函数声明的等号右侧。支持范围见[服务端说明](../Server/README.md)。

| 模块 | 功能 |
| --- | --- |
| [auth](../Protocol/ripple/v1/auth.rl) | 初始化、注册验证码、注册、重设验证码、重设密码、密码登录、恢复会话、续期、退出 |
| [user](../Protocol/ripple/v1/user.rl) | 本人资料、部分更新、按 ID 或邮箱精确查询 |
| [contact](../Protocol/ripple/v1/contact.rl) | 好友及申请列表、申请、同意或拒绝、移除、私有备注 |
| [group](../Protocol/ripple/v1/group.rl) | 创建、资料、成员、加入、审核、退出、解散、群资料与策略 |
| [conversation](../Protocol/ripple/v1/conversation.rl) | 会话列表、个人免打扰、同步草稿及会话状态 |
| [message](../Protocol/ripple/v1/message.rl) | 发送、结果查询、设备授权、分页历史、本人删除、作者撤回、按截止 ID 清除私聊历史 |
| [receipt](../Protocol/ripple/v1/receipt.rl) | 批量送达、逐条已读、已读名单 |
| [transfer](../Protocol/ripple/v1/transfer.rl) | 初始化、上传块、查询偏移、完成、取消、下载块 |
| [sync](../Protocol/ripple/v1/sync.rl) | 快照边界、增量事件 |
| [call](../Protocol/ripple/v1/call.rl) | 发起通话、改变状态、交换信令和订阅来电。接听后才下发本端临时 ICE 配置，见[通话说明](Calls.md) |

### 私聊和资料字段

目录包含预留协议，可用范围见[服务端说明](../Server/README.md)。客户端通过账号事件流补拉私聊消息、逐条回执和删除记录。联系人、群和会话摘要仍按订阅提示重新读取。快照切换保留为后续设计。

- 协议定义的同步事件使用 `SyncEvent.sync_seq` 作为账号序号，`message`、`receipt`、`deleted`、`suppressed` 各自使用独立构造器。每个事件都占一个序号。消息所含 `MessageKey.message_id` 只在所在会话内排序。[补拉](Synchronization.md)以 `through_seq` 返回本页最后覆盖的连续序号。
- `ChatMessage.my_receipt` 供接收者使用，`ChatMessage.author_summary` 供作者使用。逐条回执及未读计数见[消息说明](Message.md#回执)。删除时 `DeleteMessagesRequest.for_everyone` 默认为假。设为真时只允许作者撤回自己的消息。
- `User.avatar_file_id` 表示头像标识。`User.avatar` 返回当前头像的 `FileInfo`，支持下载后校验大小和摘要。上传用途为 `USER_AVATAR`，下载来源为 `DownloadChunkRequest.user_id`。更新时 `UpdateProfileRequest.avatar_file_id` 省略表示保留，空字节串表示移除。

### 约定与限制

- 时间戳统一为 UTC Unix 毫秒。业务 UUID 为 16 字节网络顺序 UUIDv4。账号、用户、群 ID 与业务序号取正值，0 用于未指定值或起始游标。
- `operation_id` 在同一账号和方法内标识一次写操作。重试复用原操作 ID 与全部参数，包括删除列表的顺序。相同请求不得重复执行，复用操作 ID 改变参数将被拒绝。删除重试返回原确认。资料更新重试返回当前公开资料，避免旧响应覆盖新头像。鉴权前以挑战或当前设备为作用域。
- `PageRequest.limit` 与 `GetUpdatesRequest.limit` 缺省 50，最多 256。服务端按完整帧大小提前截页，返回实际进度。单个事件必须能放入一页。v1 保守限制单个序列化消息体不超过 256 KiB，文件内容走分块通道。
- 原生客户端心跳默认 30 秒，90 秒无对端有效响应重连。连接超时 10 秒，普通 RPC 15 秒。断线重连使用带随机抖动的 1 至 60 秒指数退避，成功后重置。浏览器的 WSS 建连超时为 9 秒，RPC 超时为 18 秒，重连间隔从 700 毫秒倍增至 20 秒。超时不表示业务一定未提交。
- 新层要保留已支持的 RL 构造器声明和对应回归向量。修改已发布签名会改变 ID，升级流程见[分层与存储](../Language/README.md#分层与存储)。

## 验证

构建 `rl-compiler` 后，在项目根目录运行 `python.exe -B Protocol/tests/check_protocol.py`。脚本调用已有的 rlc，复算 ID、校验字段与请求响应配对并验证 Ping。真实的 Rust 服务端与客户端联调见[隔离验证](Connection.md#隔离验证)。

[服务端 WSS 测试](../Server/src/network/websocket/tests.rs)覆盖握手、来源、平台和帧边界。[浏览器恢复测试](../Client_Web/tests/recovery.py)覆盖空闲续期、重新订阅、断线恢复、登录替换和退出。[登录名额测试](../tools/check_private.py)在隔离 MySQL 中让两个平台并发申请最后一个名额，检查已有会话和设备公钥是否保留。
