# Ripple 服务端

Rust 和 Tokio 实现 TCP、TLS 1.3 和 [RL RPC](../Docs/Protocol.md)。不带 `--email` 时仅提供连接探测。业务服务使用 `--email --bind <IP:端口> --cert <证书链> --key <私钥>`，通过 MySQL 8.4 持久化。启动方式见[连接与联调](../Docs/Connection.md)。

## 正式账号

- [真人私聊](../Docs/PrivateChats.md)只接受带设备封装的密文，服务端维护公钥目录和投递权限。通话结束由服务端为双方生成唯一的[通话记录](../Docs/Calls.md#通话记录)。群聊和机器人保持服务端可读。

- [邮件验证码](../Docs/Email.md)分别用于注册和重设密码。登录使用邮箱和密码。首次部署按说明配置两个独立模板并初始化发信计数，两种邮件合计上限为 100 次尝试，跨日和重启均不重置。
- 支持会话恢复、刷新、退出、公开资料、联系人申请、好友私聊及逐条已读、删除、撤回、图片、音频和 MP4。头像仅可由本人更新，允许登录用户查看当前头像。
- [SyncDialogs 与 Ripple Bot](../Docs/Dialogs.md) 支持私有文字草稿、会话管理和内置机器人。启用[智谱问答](bot/README.md)并经用户确认后，Bot 私聊的普通文字自动触发连续对话，`/echo 内容` 仅测试回声。
- [群聊](../Docs/Groups.md)按成员期过滤消息。支持群资料、文字、图片、语音和圆形视频。每个下载分块重新验证成员身份、消息可见性及文件引用。支持群主修改群名和头像、切换入群审批、处理申请，以及按成员期计算逐条已读和未读数。
- 支持联系人私有备注及[一对一通话信令](../Docs/Calls.md)，媒体使用 WebRTC，支持直连和[可选的 TURN 中继](../Docs/Calls.md#部署-turn)。
- 本次服务仅接受新 Layer 1，包含[私聊动态](../Docs/Protocol.md#私聊动态)、设备授权与[可靠投递](../Docs/MessageDelivery.md)。旧账号和消息不迁移。按[初始化说明](../Docs/Database.md#初始化与启动)在空库 `ripple_layer1` 执行[一次性建库脚本](migrations/mysql/0001_layer1.sql)，再配置[运行权限](deploy/mysql_layer1_grants.sql)。`RIPPLE_EMAIL_MEDIA_DIR` 指向独立的 `email-media-layer1` 目录，附件总容量上限 128 MiB。每套库和附件由一个服务进程负责。
- 真人私聊复用本机 MySQL 8.4 的 InnoDB 队列。受理新任务前检查 `innodb_flush_log_at_trx_commit=1` 及数据卷余量。后台任务在启动时和收到唤醒后处理队列，并定期检查积压。部署权限和容量要求见[队列说明](../Docs/Database.md#真人私聊投递队列)。
- 公开资料支持单行自由填写性别。修改时省略保留原值，空串清空。[资料事务](../Docs/Database.md#公开资料与重试)将资料、操作摘要和变动提示一起提交。登录即订阅有权接收的资料变更，断线后需重新核对可见范围和当前版本。

## 代码入口

| 职责 | 实现 |
| --- | --- |
| 启动与配置 | [main](src/main.rs)、[config](src/config.rs)、[application](src/application.rs) |
| 网络与分派 | [连接](src/network/connection.rs)、[网关](src/gateway/gateway.rs)、[分派](src/gateway/dispatcher.rs)、[帧](../Protocol/rust/src/frame.rs) |
| 认证与会话 | [注册和登录](src/service/email_auth.rs)、[邮件](src/service/mailer.rs)、[持久化会话](src/session/durable.rs) |
| 私聊与通话记录 | [设备公钥和密文校验](src/service/device_keys.rs)、[消息事务](src/repository/mysql_messages/mutations.rs)、[通话结果](src/service/call_service/records.rs) |
| 消息与资料 | [好友私聊](src/service/direct_service.rs)、[变更通知](src/service/change_events.rs)、[个人资料](src/service/profile_service.rs)、[资料通知](src/service/profile_events.rs)、[群聊](src/service/group_service.rs) |
| Ripple Bot | [命令与后台处理](src/service/bot.rs)、[任务事务](src/repository/mysql_messages/mutations/bot_jobs.rs)、[模型请求](bot/zhipu.py) |
| 存储 | [历史分页](src/repository/history.rs)、[私聊](src/repository/mysql_messages.rs)、[群聊](src/repository/group_repository.rs)、[资料](src/repository/profile_repository.rs)、[附件](src/repository/file_repository.rs) |

## 验证

在工程根目录执行 `cargo test --workspace --locked` 检查 Rust 单元测试。实际数据库与客户端交互另见[隔离验证](../Docs/Connection.md#隔离验证)。真实邮件需要独立测试，不能由本地邮件桩结果推断送达。
