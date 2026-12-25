# 群聊与建群资料

## Android 使用

主页点「+ → 群聊」打开独立的 [GroupCreateActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupCreateActivity.kt)。填写群名称即可创建。可点头像从系统选择图片，预览后可移除，也可填写多行群介绍。点「按群号加入」切换到输入群号，返回时保留建群草稿。成功后直接进入群聊。

头像显示在会话列表、聊天顶部栏和群资料页。点击群聊顶部头像查看群介绍、群号和成员，点群号可复制。群号属于当前服务，演示账号和邮箱账号不能跨服务加入同一群。**所有知道群号的同一服务用户都能加入**，适合公开测试群。不要用群号保护敏感内容。

群内支持多行文字、表情和历史记录。服务器使用 MySQL 时，重新登录或服务重启后从服务器恢复。Android 的每群草稿与已加载的群消息暂存在当前账号内存中，退出登录时清空。尚无离线群缓存、审批入群、已读、未读数、删除、群附件与通知推送服务。成员昵称为入群时的公开名称。Windows CLI 暂无群聊界面。

## 群资料与兼容性

- 群名去掉首尾空白后为 1 至 32 个 Unicode 码点。群介绍可空，去掉首尾空白后最多 256 个码点，允许换行。Android 按码点提示长度，服务端独立校验长度和控制字符。
- Android 读取照片后校正方向，居中裁剪为 512 × 512 的 JPEG，去除原始 EXIF。上传上限 256 KiB，服务端检查 JPEG 头和尺寸，客户端仍需限制解码大小。选择照片不触发上传。创建时随请求提交，群信息、图片和群主成员记录一起写入。
- [HelloResponse](../Protocol/ripple/v1/auth.proto) 的 `supports_group_profiles` 表示支持保存头像和介绍。旧版服务端未声明时，Android 仍可只填名称创建，带新字段的请求会提示升级，避免静默丢失资料。
- 客户端不指定 `avatar_file_id`。服务端分配 16 字节标识，`ListGroups` 含介绍和标识，不含图片。只有当前成员显式请求 `GetGroup.include_avatar` 才返回图片。Android 依据标识按需拉取，头像与群消息附件相互独立。
- 建群草稿和操作仅在当前账号的进程内保留。重连时复用原操作标识。退出或解散后，客户端清理本地群资料中的图片和介绍。当前支持建群时设置，尚无建群后的资料编辑入口。

## 读写与可见性

- [协议](../Protocol/ripple/v1/group.proto) 中的群 ID 同时是会话 ID。私聊 ID 大于正 32 位整数，不与群混用。创建时仅接受开放群，创建者成为群主。服务端限制每账号最多 64 个群、每群 128 名成员。
- [服务端](../Server/src/service/group_service.rs) 从已鉴权会话取得操作者，按账号、操作 UUID 和请求摘要去重。相同请求重放原应答，同键异参拒绝。写事务先锁账号，再锁群。群主只能解散，普通成员只能退出。免打扰按个人保存。
- 文字上限 4096 个 UTF-8 字节。服务端分配群内消息号和时间。读取历史需要当前成员身份，且每条记录必须位于一次有效成员期的左闭右开区间。退群重进可以读取曾经在群期间的消息。首屏取最近 40 条并按正序显示，下一批游标绑定用户、群和排他上界，每次重新检查成员身份。
- `ListGroups.watch_changes` 按连接开启通知，`watching` 确认支持，`muted_group_ids` 只含本批本人已静音的群。事务提交后只通知相关账号。协议 [Event.group_list_changed](../Protocol/ripple/v1/frame.proto) 为空，可合并，不推进私聊同步序号。旧客户端默认不订阅。通知只用于在线同步，静音不会阻止同步。
- Android 共用一个登录连接。首次连接、重连、收到通知或空闲校准时检查群版本，仅按需读取历史。群通知在单进程内分发，断连靠重新查询恢复。一次处理至多两个变化的群，打开的群优先。突发消息超过一批时保留最新窗口和向前读取的游标。旧服务器返回不支持时保留私聊与登录状态。

## MySQL 与验证

演示库和邮箱库分别先执行 [0006_groups.sql](../Server/migrations/mysql/0006_groups.sql)，再应用 [0009_group_profiles.sql](../Server/migrations/mysql/0009_group_profiles.sql)，各一次。完整顺序见[数据库](Database.md)和[邮箱](Email.md)。0009 给 `ripple_groups` 增加介绍、头像标识和图片，原群默认为空介绍且无头像。群表独立于私聊表，服务启动时不自动迁移。运行账号对 `ripple_group_actors`、`ripple_groups`、`ripple_group_periods` 需要 SELECT、INSERT、UPDATE 权限，对 `ripple_group_messages` 和 `ripple_group_operations` 需要 SELECT、INSERT 权限。消息正文为 Protobuf 编码，未做应用层静态加密。内存演示模式重启后清空。

[服务测试](../Server/src/service/tests/groups.rs) 覆盖权限、去重、重入、游标与通知。隔离 MySQL 用例只接受本机 `ripple_group_test` 测试库，需要预先应用 0006 和 0009。[本机 TLS 检查](../tools/check_groups.py) 另需完整的演示库迁移、服务端、OpenSSL、protoc 和 Python protobuf。测试仅绑定回环地址，使用临时证书和两条 Android 协议连接，在进程重启后核对头像、介绍和历史。脚本默认使用 Debug，Release 可运行 `python -B tools/check_groups.py --binaries target/release`。使用一次性空库，通过进程环境提供连接配置，禁止使用线上服务。
