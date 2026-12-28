# Ripple v1 服务端存储

当前源码中的资料、消息、会话和幂等结果包含 RL 二进制数据。部署时为 Ripple 使用新建的独立业务库，按顺序初始化表结构。仅更新表结构无法转换原有二进制记录。详情见[分层与存储](../Language/README.md#分层与存储)。

首次从旧协议切换时，先停止旧服务写入，同时备份业务库与附件。新库建表后，将 `ripple_accounts` 和 `ripple_groups` 的自增起点分别设到旧库对应表的下一个可用编号，避免旧二维码指向新用户或新群。新库使用单独的附件目录。独立维护的累计发信计数沿用原文件。

## MySQL 8.4 群聊

邮箱库执行 [0006_groups.sql](../Server/migrations/mysql/0006_groups.sql) 和 [0009_group_profiles.sql](../Server/migrations/mysql/0009_group_profiles.sql)。当前群头像直接保存在 `ripple_groups.avatar_jpeg`，与 `avatar_id` 同时为空或同时赋值，介绍最多占 1024 字节。群表权限、成员期、消息与重试处理见[群聊](Groups.md)。邮箱库还需应用 [0007_email_contacts.sql](../Server/migrations/mysql/0007_email_contacts.sql) 和 [0008_email_passwords.sql](../Server/migrations/mysql/0008_email_passwords.sql)。后者仅适用于已清空账号与旧挑战的邮箱库。授权见[邮箱联系人](Email.md#联系人与群聊)。

## 邮箱好友私聊

邮箱专用库使用 [0001 私聊](../Server/migrations/mysql/0001_private_chat.sql)、[0002 附件](../Server/migrations/mysql/0002_files.sql)、[0003 身份](../Server/migrations/mysql/0003_email_auth.sql)、[0004 回执与删除](../Server/migrations/mysql/0004_message_events.sql)、0006 至 0009 和 [0010 会话索引](../Server/migrations/mysql/0010_friend_chats.sql)。已执行 0003、0006 至 0009 的库按顺序补齐 0001、0002、0004、0010 和 0011，各脚本仅应用一次。授权在邮箱专用库内按表设置。

| 表 | 应用账号权限 |
| --- | --- |
| `ripple_conversations`、`ripple_messages`、`ripple_message_copies` | SELECT、INSERT、UPDATE |
| `ripple_message_events`、`ripple_delete_operations` | SELECT、INSERT |
| `ripple_files` | SELECT、INSERT、UPDATE、DELETE |

两名成员按用户 ID 升序锁定联系人记录，在同一事务内验证关系并追加消息或更新回执。会话 ID 由两个用户 ID 组成，消息编号仅在会话内唯一。附件目录与邮箱库一一对应，备份和恢复要同时处理两者。详见[邮箱部署](Email.md#好友私聊与媒体)。

公开个签与昵称、头像一起序列化在 `ripple_profiles.profile` 中。空个签在 RL 中读取为空串。按邮箱查找复用 `ripple_accounts.email_key` 等值查询，不增加明文邮箱列或修改登录数据。

## 初始化与启动

1. 在 MySQL 8.4 新建专用空库。按顺序执行 [迁移目录](../Server/migrations/mysql/) 内的 0001、0002、0003、0004、0006、0007、0008、0009、0010、0011、0012、0013、0014、0015。编号 0005 已停用。脚本各执行一次，服务启动时不会自动迁移。
2. 已执行到 0010 的库先追加 [0011](../Server/migrations/mysql/0011_account_profiles.sql)。`ripple_profiles` 在第一次编辑时写入资料，运行账号需要 SELECT、INSERT、UPDATE。`ripple_profile_operations` 用账号和操作 ID 记录请求摘要，需要 SELECT、INSERT。新表不复制邮箱或凭证。资料编辑只在账号表使用 `FOR SHARE`，使用资料表的主键行锁串行化并发写入。回归应使用与运行服务相同的表级权限，账号表仅授予 SELECT 和 INSERT，避免高权限账号掩盖锁权限问题。
3. 分离迁移账号和应用账号。认证表、联系人表和群表权限分别见[邮件](Email.md)与[群聊](Groups.md)。在服务环境配置 `RIPPLE_MYSQL_URL`、`RIPPLE_AUTH_KEY_FILE`、`RIPPLE_EMAIL_MEDIA_DIR` 和[邮件服务参数](Email.md#服务端)。
4. [文件仓库](../Server/src/repository/file_repository.rs) 以服务端生成的标识存储附件，当前容量共计 128 MiB。不要让多个服务同时写同一目录。旧头像撤销访问与物理回收是两件事。备份与恢复需同时保护数据库、附件目录和对应的应用密钥。
5. 验证使用空白的本机 `*_test` 库，参见[联调说明](Connection.md)。当前 MySQL 消息与附件不提供端到端加密。以下 PostgreSQL 内容为设计资料。

## 会话与机器人迁移

正式库执行至 0011 后，备份再应用 [0012_dialogs.sql](../Server/migrations/mysql/0012_dialogs.sql)。预留 ID 1，迁移前确认没有冲突。迁移插入不可登录的系统身份、为老账号补联系人锁及已接受的机器人关系，再创建 `ripple_dialogs`。新注册账号在注册事务内完成相同初始化。运行账号新增该表 SELECT、INSERT、UPDATE，其他权限沿用上文。每个账号的对话状态按本人联系人锁分配递增修订号；空草稿也保留记录以传递清空动作。详见[会话同步](Dialogs.md)。

已有 0012 的部署先备份并核对 `SHOW CREATE TABLE ripple_sessions`，再应用 [0013_windows_desktop.sql](../Server/migrations/mysql/0013_windows_desktop.sql)。MySQL 8.4 上 0003 自动分配的 `ripple_sessions_chk_1` 由一个原子 ALTER 替换为命名约束 `ripple_sessions_platform`。若自建库改过约束名，先核实定义再匹配实际名称。保持 `(user_id, platform)` 主键，Android、Windows CLI、Windows 桌面依次为 1、2、3。相同平台登录替换旧会话，其余会话保持有效。升级数据库后再发布新服务。

## PostgreSQL 历史设计

以下内容保留早期 [PostgreSQL 15+ 迁移](../Server/migrations/0001_ripple.sql) 的事务设计和后续业务需求，仅供参考。不要在 MySQL 中执行该脚本或下方的 PostgreSQL 用例。下文涉及的函数、视图和完整业务流程仍待在 MySQL 中逐项实现与验证。

### 数据与权限

| 范围 | 存储规则 |
| --- | --- |
| 账号 | 用户与群组分别使用正的 32 位整数。邮箱规范化后用服务密钥计算 32 字节查询摘要，原邮箱和资料以密文保存。 |
| 会话 | 私聊 ID 的高 32 位是较大用户 ID，低 32 位是较小用户 ID。群会话 ID 等于群 ID。私聊在好友申请获批时创建，重新添加复用原会话。 |
| 消息 | 主键是 `(conversation_id, message_id)`。消息号从 1 开始，仅在所在会话内递增。客户端消息 ID、设备、会话令牌所属的 session、文件及操作标识等 UUIDv4 按 16 字节网络序转换。 |
| 时间 | 数据库存 `timestamptz`，对外统一转换为 UTC Unix 毫秒，舍去亚毫秒部分。顺序由消息号和同步序号决定。 |
| 保存期限 | 已提交消息、回执、删除标记、去重记录、附件和同步事件长期保留。验证码和登录凭证单独过期。 |

仅受信任的服务端角色可访问此模式。函数使用调用者权限，视图会包含多个账号的行。**所有查询和函数的账号参数必须来自当前有效会话**，包括历史、列表、分块下载和回执。为运行角色显式授予必要权限，禁用客户端直连。数据库不能代替登录鉴权。

服务端在写入前将序列化正文、资料、事件及文件元数据封装为含密钥版本、随机数和认证标签的密文。密钥在数据库之外管理。对象、数据库卷和备份也需加密，禁止日志输出明文、验证码或令牌。SQL 保留可索引的标识、时间和关系，只检查字节与关联约束，无法验证传入的内容是否真正加密。

### 写入事务

采用 `READ COMMITTED`，每个 RPC 一次事务。锁定顺序为幂等键、会话、相关业务记录、按账号 ID 升序的同步计数行。提交后才回复成功和推送。死锁或序列化冲突需用原幂等键重试整个事务。

1. **注册与登录**。锁定 `ripple_challenges` 的当前注册挑战，核对验证码、到期时间及尝试次数，成功时一次性消费并写入 `ripple_accounts`，禁止覆盖已有密码。登录单独校验密码，按 `(user_id, platform)` 原子替换 `ripple_sessions`，1 表示 Android，2 表示 Windows CLI。每次写入确认 session 仍有效，通知并断开旧连接。访问和刷新令牌只保存校验值。登录前的操作重试、限流和凭证轮换由认证服务负责。
2. **联系人与群组**。双向同一对用户仅有一条进行中或已通过且未移除的申请。建群同时建会话与群主成员记录。入退群、申请审批和解散先锁会话，校验操作者与群状态，更新成员、群版本和事件。插入成员时触发器计算起点，退出时更新 `left_at` 即可。成员期是左闭右开区间，离群期间的消息在重新加入后仍不可见。解散时关闭所有成员期。免打扰只更新个人设置。
3. **发送**。Rust 校验消息类型、提及范围及文件属性。系统和通话记录只能由服务端生成。对标准化的会话、内容、附件标识等业务输入计算稳定的 32 字节带密钥摘要，不含 RPC 请求号、随机数和密文。调用 `send_message`，按发件人与 `client_message_id` 去重，同键异参拒绝。函数校验好友或群成员资格，同事务分配消息号、保存正文、冻结收件范围、为各账号写入同步事件。重试只返回原消息号与时间，删除后仍保留去重约束。
4. **回执**。调用 `record_receipts`，送达传 `false`，已读传 `true`。同一会话每批 1 至 256 个明确的正消息号。任一消息不可见或由本人发出时整批拒绝。首次已读补齐缺失的送达时间，重复上报保留首次时间。仅通知作者与回执账号。提交前从 `visible_messages` 取本人结果，只有作者可从 `author_receipts` 统计收件人数、送达、已读及查询已读名单。
5. **删除**。调用 `delete_messages`，每批 1 至 256 个明确的正消息号，返回实际新增删除标记的 ID。只隐藏本人副本，同账号所有平台通过同步事件收敛。其他账号的历史及已产生的回执不受影响。带 `operation_id` 的已登录写请求必须由服务端在同一事务中结合 `operations` 去重，同键同参返回原结果，禁止缓存消息正文。

### 同步与读取

- `sync_heads` 缺行时序号为 0。消息、回执、删除由上述函数写事件。联系人、群组、会话设置、资料由服务端在业务事务内按账号顺序调用 `append_event`，类型依次为 4 至 7。事件里不得复制聊天正文或附件内容。
- 新设备在一致的读视图中取得账号、列表、可见历史与 `through_seq`，由服务端管理绑定账号的分页快照。快照失效需重建。每页返回前用最新权限和删除标记再过滤，防止旧快照恢复已删内容。客户端从该序号继续补差。
- `read_sync` 按账号从 `after_seq` 后开始取 1 至 256 条，RPC 未指定数量时由服务端传入 50。消息和回执事件只存引用，按当前账号的可见视图补齐数据。已删除引用转为同序号的删除事件。其他失权事件用 `Suppressed` 占位。实时推送采用相同过滤。每台设备仅在本地事务成功后推进连续游标。
- 历史、搜索、最新消息与未读数均基于 `visible_messages`。未读数统计本人可见、由他人发送且本人尚无已读时间的行。同步、收包与读取历史均不能自动上报已读。

### 附件

上传用途 1 为聊天、2 为用户头像、3 为群头像。大小限制取服务配置并须在 0 至 `2^63 − 1` 字节内。按上传 ID 锁定进度，校验所有者和偏移，除末块外每块 65,536 字节。重复块须校验一致后返回当前偏移。先可靠写入临时对象，再更新进度。完成时核验总长度和 SHA-256，确保持久对象就绪后插入 `files`。同一上传只产生一个文件 ID。对象存储与数据库不共享事务，服务端必须处理失败重试与未提交孤儿对象。

每块下载均重新校验来源。聊天文件和缩略图用 `visible_attachments` 同时匹配账号、会话、消息与文件 ID。头像由服务端检查当前头像引用、用途及资料可见性。绑定时核验所有者，已使用文件再次发送前需检查仍有可见来源。禁止凭上传者身份、历史路径或文件 ID 单独读取，禁止用用户提供的文件名拼接对象路径。

### 联调验收

[消息生命周期用例](../Server/tests/message_lifecycle.sql) 可在已经迁移的独立测试库中验证以下核心路径。该脚本使用临时测试账号和事务回滚，不能指向生产库。本轮仅检查源码。

1. 两个连接并发重试同一条消息，首次响应丢失后仍只有一条消息及每账号一个创建事件。同键改变会话或正文应失败。
2. 同一账号两台设备跳读 101 和 103，102 保持未读，重复回执不增加人数。中途退群再加入无法获得缺席期间的正文或附件。
3. 删除后使用旧快照、旧游标、重发请求、文件及缩略图下载逐一检查，均不能取回本人已删除的内容，其他收件人仍可查看。
4. 中断上传后重传末块并重复完成，文件 ID 不变。回滚一次发送后，下次成功写入的消息号与账号事件序号仍连续。

## 联系人备注迁移

已有 0013 的库先备份，再执行 [0014_contact_remarks.sql](../Server/migrations/mysql/0014_contact_remarks.sql)。`ripple_contacts` 的双方分别使用 `applicant_remark` 与 `target_remark`，默认空串。`ListContacts` 只投影查询账号自己的备注，`SetContactRemark` 在事务中检查活跃好友关系。修改不更新共享时间戳，仅唤醒本人的其他连接。不在公开资料、消息和群成员信息中回传。服务启动会检查新列。

## 群管理和逐条已读

[0015_group_management.sql](../Server/migrations/mysql/0015_group_management.sql) 在 `ripple_groups` 增加 `join_policy`，已有群沿用开放规则。新建群由服务端写入所选策略，省略时采用审批。`ripple_group_requests` 仅存待审记录，对群和申请人设置唯一键。`ripple_group_reads` 以群、消息、阅读者为主键，保存首次已读时间。部署前按[群表授权](Groups.md#mysql-与验证)设置运行账号权限，启动检查会核对新增列和表。
