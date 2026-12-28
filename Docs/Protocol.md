# Ripple v1 通信协议

唯一字段定义位于 [Protocol/ripple/v1](../Protocol/ripple/v1/)。导入根为 `Protocol/`，包为 `ripple.v1`。无 gRPC 依赖。Android、Windows 桌面、Windows CLI 和服务端共用 Rust 协议定义和编解码器。

## 公开资料与查找

[User](../Protocol/ripple/v1/user.proto) 的 `bio = 6` 是公开单行个签，最多 140 个 Unicode 码点，拒绝控制字符、行分隔符和双向文字控制符。服务端去掉首尾空白后保存，空字符串表示未设置。`UpdateProfileRequest.bio = 4` 有独立存在性，省略保留原值，传空串清除。个签与昵称、头像共用记录版本和操作 ID。读者可以是未加好友的已登录用户。

`FindUserRequest.query` 二选一，`user_id = 1` 或 `email = 2`。邮箱复用登录时的规范化与精确索引，结果只包含公开 User。查询不自动建立关系，后续申请仍传用户 ID。详见[查询限制与隐私](Email.md#按用户-id-或邮箱查找与申请)。

## 数据帧

TCP 建立后先做 TLS 1.3 握手。TLS 解密后的流按下列格式连续解析，一条 TLS 记录可以包含多个帧，也可以只含半帧。

| 偏移 | 长度 | 内容 |
| --- | --- | --- |
| 0 | 4 | 无符号大端整数 N，仅计后续 Frame 序列化后的字节数 |
| 4 | N | 一条 Protobuf [Frame](../Protocol/ripple/v1/frame.proto)，不再添加 varint 长度 |

逐字节累积头部，检查 `1 <= N <= 1,048,576` 后再申请空间。收满 N 字节才解析，余下数据继续处理下一帧。长度非法、截断后连接关闭或不可解析的数据不可继续拼接至新连接。写端维护发送偏移。帧长度与 TLS 开销无关。

v1 Ping 示例，版本 1，请求号 1，类型 4，方法为 0，Ping 为空消息。测试向量按字段号顺序编码，解码器不能依赖字段顺序。

```text
00 00 00 08 | 08 01 10 01 18 04 6A 00
```

[Rust 编解码器](../Protocol/rust/src/codec.rs) 实现帧边界与载荷校验。[服务端帧读写](../Protocol/rust/src/frame.rs) 保留完整帧读取任务。Android、Windows 桌面与 CLI 通过[共享传输层](../Client_Core/src/transport.rs) 在连接中保存读偏移和首字节起算的期限。半帧期间可以独立发送，唤醒空闲等待不会重置已读取的内容。协商错误由服务端网关应答，客户端收到不匹配的帧版本时终止连接。

[平台标识](../Protocol/ripple/v1/common.proto) 中 Android 为 1、Windows CLI 为 2、Windows 桌面为 3。Hello 必须传入对应平台。同一账号在三个平台可同时在线，每个平台独立替换本平台的旧会话。

未来浏览器接入允许使用 WebSocket 所需的 HTTP 握手。握手完成后仍由 Ripple 处理 Hello、鉴权与业务 RPC。详见[握手范围和二进制消息封装建议](Connection.md#websocket-握手约定)。

## 分派规则

- `Frame.version` 为主版本，v1 握手使用 1。首个业务请求为 Hello，包含支持版本、设备 ID、平台和客户端版本。选择无交集时返回 UNSUPPORTED_VERSION 并断开。协商值不得提高本地帧上限。
- `type` 与 `packet` 必须匹配。REQUEST 与 RESPONSE 共用非零 `request_id` 和相同 `method`。请求号在同一连接内不复用，断线清理未完成请求。业务重试使用新请求号。
- `method` 必须等于请求或成功响应的 `payload` 字段编号。失败仅设 `Response.error`，保留原请求号和方法。类型不符返回 PROTOCOL，不调用业务处理器。未知方法返回 UNSUPPORTED_METHOD，未知的可选字段按 Protobuf 兼容规则跳过。
- EVENT 为服务端推送，`request_id=0`。PING 与 PONG 共用同一个非零请求号。三者方法号均为 0。可补发的账号事件走 SyncEvent，设备会话失效与通话信令独立推送。
- `HelloResponse.supports_group_profiles`（字段 7）声明支持[群资料](Groups.md)。[CreateGroupRequest](../Protocol/ripple/v1/group.proto) 增加 `description`（5）和 `avatar_jpeg`（6）。`Group.description`（8）随列表返回，`Group.avatar_file_id`（4）由服务端分配。创建请求中的 `avatar_file_id` 必须留空。群头像最多 256 KiB，成员按需设置 `GetGroupRequest.include_avatar`（2）读取 `GetGroupResponse.avatar_jpeg`（3）。
- 仅在群成员鉴权通过后，`ListMembers`（43）通过现有 `GroupMember.user` 返回公开资料及当前头像文件描述，客户端按需获取缩略图。群成员资料没有邮箱、个人备注或图片字节。
- 建群省略 `join_policy` 时默认审批。群主通过 `UpdateGroup`（49）部分更新群名、头像和审批开关。省略字段表示保留，显式空字节头像表示移除。`JoinGroup` 返回申请状态，待审期间没有成员权限。群主使用 `ListJoinApplications`（45）及 `DecideJoin`（46），后者需要群号、申请 ID 和显式的是否同意。
- 新增的 `Event.group_list_changed` 使用字段 4，消息体为空。仅当客户端通过 `ListGroupsRequest.watch_changes`（字段 2）订阅时推送，重新登录、恢复会话和重连后重新订阅。`ListGroupsResponse.watching`（字段 3）确认订阅，`muted_group_ids`（字段 4）列出当前批次的个人静音群号。通知不带账号序号，合并后读取群列表并按版本检查历史。详见[群聊同步](Groups.md)。
- [错误码](../Protocol/ripple/v1/error.proto) 是机器可读的稳定值。只有可重试错误或连接中断可自动重试，遵守 `retry_after_ms`。客户端将错误码映射至本地化文案。业务权限不足不能触发清空登录态。

### 邮箱私聊

- [ListContactsRequest.watch_changes](../Protocol/ripple/v1/contact.proto) 字段 2 订阅联系人和好友私聊变动。重新绑定会话后重新订阅。`Event.inbox_changed` 字段 5 是不含业务数据的合并通知。收到后刷新联系人和会话，需要时再取历史。
- [Conversation](../Protocol/ripple/v1/conversation.proto) 字段 9 `revision` 表示本人视角的最新变更序号。字段 10 `last_message` 是最近可见消息的预览，媒体按类型给出图标。会话列表最多 129 项，包含机器人。已读按实际可见消息 ID 单独上报。
- [SyncDialogs](Dialogs.md#syncdialogs) 使用方法 52，按账号读写文字草稿、置顶、免打扰、归档和列表删除位置。变更由本人收件箱事件唤醒，修订号与消息进度独立。
- [GetHistoryRequest](../Protocol/ripple/v1/message.proto) 字段 3 `include_media` 让私聊和群聊取得真实的附件描述，默认只返回文字和类型图标。历史按会话内消息 ID 升序返回，每次最多 64 条，向前分页使用与账号和会话绑定的 20 字节游标。
- 私聊和群聊共用分块上传和下载 RPC。发送时校验上传者及附件用途。下载时按会话、消息号和文件标识逐块鉴权，群聊还要求当前在群并且关联消息位于本人某段成员期内。客户端校验完整文件摘要。删除和撤回仅支持私聊。群聊也使用 `ReportRead`（71），每批 1 至 64 个互异消息 ID。作者读取 `author_summary`，其他成员读取 `my_receipt`。群列表的 `unread_count` 与群主可见的 `pending_count` 分开计算。群聊暂未开放已读名单。

### 资料与阅读位置

- `HelloResponse.supports_profiles`（6）声明支持正式账号资料。`User.revision`（4）标识资料版本。`UpdateProfile` 只允许修改本人，写入和重试使用同一操作 ID。新头像必须引用本人上传的合法 JPEG，最大 1 MiB。已登录用户仅能按资料 ID 读取当前头像。
- `GetHistoryRequest.seek` 在 `around_message_id`（4，定位）与 `after_message_id`（5，向后翻页）中选一。向前翻页沿用原游标。`GetHistoryResponse.has_newer`（3）表示还有后续可见消息。每一页都受好友关系或群成员可见区间限制。用户滚动位置和逐条已读分开处理。

## RPC 目录

| 方法号 | 契约 | 功能 |
| --- | --- | --- |
| 10、13–15 | [auth](../Protocol/ripple/v1/auth.proto) | Hello、会话恢复、续期、退出。11 和 12 及原名称保留，不再分派 |
| 16 | Register | 验证注册挑战并设置首个密码。返回空成功响应，不签发会话 |
| 17 | PasswordLogin | 邮箱和密码登录，返回账号会话 |
| 18 | RegistrationCode | 申请仅用于注册的邮件验证码，复用 SendEmailCode 的消息结构 |
| 20–22 | [user](../Protocol/ripple/v1/user.proto) | 我的资料、修改、按 ID 查人 |
| 30–34 | [contact](../Protocol/ripple/v1/contact.proto) | 联系人及申请列表、申请、同意或拒绝、移除、设置私有备注 |
| 40–49 | [group](../Protocol/ripple/v1/group.proto) | 创建、资料、群列表、成员、加入、申请列表、审核、退出、解散、编辑资料及入群规则 |
| 50–51 | [conversation](../Protocol/ripple/v1/conversation.proto) | 会话列表、个人免打扰 |
| 60–62 | [message](../Protocol/ripple/v1/message.proto) | 发送、分页历史、本人删除或作者撤回 |
| 63 | [ClearPrivateHistory](Dialogs.md#为对方删除) | 仅私聊，按明确的截止消息 ID 清除双方历史 |
| 70–72 | [receipt](../Protocol/ripple/v1/receipt.proto) | 批量送达、批量已读、作者查询已读名单 |
| 80–85 | [transfer](../Protocol/ripple/v1/transfer.proto) | 初始化、上传块、查询偏移、完成、取消、下载块 |
| 90–91 | [sync](../Protocol/ripple/v1/sync.proto) | 快照边界、增量事件 |
| 100–103 | [call](../Protocol/ripple/v1/call.proto) | 发起通话、改变通话状态、交换信令、订阅来电。仅在已接听的 `ChangeCallResponse.ice` 和 `CallEvent.ice` 下发本端临时配置，见[通话说明](Calls.md) |

### 私聊和资料字段

目录包含预留协议，可用范围见[服务端说明](../Server/README.md)。当前客户端以列表变更事件触发拉取，读取会话摘要和授权历史。通用同步序号属于协议设计。

- 协议定义的同步事件使用 `SyncEvent.sync_seq` 作为账号序号，`message`、`receipt`、`deleted`、`suppressed` 分别占字段 10、11、12、17。每个事件都占一个序号。消息所含 `MessageKey.message_id` 只在所在会话内排序。[补拉](Synchronization.md)以 `through_seq` 返回本页最后覆盖的连续序号。
- `ChatMessage.my_receipt` 供接收者使用，`ChatMessage.author_summary` 供作者使用。逐条回执及未读计数见[消息说明](Message.md#回执)。删除时 `DeleteMessagesRequest.for_everyone` 占字段 4，默认为假。设为真时只允许作者撤回自己的消息。
- `User.avatar_file_id` 保留字段 3。`User.avatar` 在字段 5 返回当前头像的 `FileInfo`，支持下载后校验大小和摘要。上传用途为 `USER_AVATAR`，下载来源为 `DownloadChunkRequest.user_id`。更新时 `UpdateProfileRequest.avatar_file_id` 省略表示保留，空字节串表示移除。

### 约定与限制

- 时间戳统一为 UTC Unix 毫秒。业务 UUID 为 16 字节网络顺序 UUIDv4。账号、用户、群 ID 与业务序号取正值，0 用于未指定值或起始游标。
- `operation_id` 在同一账号和方法内标识一次写操作。重试复用原操作 ID 与全部参数，包括删除列表的顺序。相同请求不得重复执行，复用操作 ID 改变参数将被拒绝。删除重试返回原确认。资料更新重试返回当前公开资料，避免旧响应覆盖新头像。鉴权前以挑战或当前设备为作用域。
- `PageRequest.limit` 与 `GetUpdatesRequest.limit` 缺省 50，最多 256。服务端按完整帧大小提前截页，返回实际进度。单个事件必须能放入一页。v1 保守限制单个序列化消息体不超过 256 KiB，文件内容走分块通道。
- 心跳默认 30 秒，90 秒无对端有效响应重连。连接超时 10 秒，普通 RPC 15 秒。断线重连使用带随机抖动的 1 至 60 秒指数退避，成功后重置。超时不表示业务一定未提交。
- 发布后不得更改编号的语义。废弃字段与枚举值保留原编号和名称，新增字段应允许旧端忽略。破坏兼容的改动新建主版本。

## 无编译检查

在项目根目录运行 `py -3 -B Protocol/tests/check_protocol.py` 或 `python3 -B Protocol/tests/check_protocol.py`。脚本检查当前平面 proto3 子集的类型、导入、编号、RPC 映射、注册与登录的独立字段及响应、Rust 分派表、握手能力、回执、删除范围、头像引用与示例。Protobuf 编译、两端互通和网络测试需单独验证。参阅 [连接联调](Connection.md)。
