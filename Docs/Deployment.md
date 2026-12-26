# 正式服务部署记录

## 2026-12-26

- `ripple-email.service` 监听 TCP 7444，沿用[公网 IPv4 覆盖配置](../Server/deploy/ripple-email.service.d/90-public-ipv4.conf)。服务已启动，仍需在主机重启后手动执行 `sudo systemctl start ripple-email`。
- `ripple-demo.service` 已停止且禁用自启，确认 TCP 7443 无监听。旧数据库与附件保留，不再由客户端访问。本轮未调整云防火墙，原有 7443 放行规则可能仍存在。
- 运行程序为 `/opt/ripple/ripple-server`，SHA-256 为 `ca28db099920c536e7164f684067354fe7606b9b7dab345ba0e15aa08437df8b`。更换前将原程序和正式库备份至主机 `/var/backups/ripple/before-0011-20261226-131147/`，已核对归档完整性。
- 在已应用 0010 的正式库追加 [0011](../Server/migrations/mysql/0011_account_profiles.sql)，按[数据库说明](Database.md#初始化与启动)授予新表所需权限。候选版本先在回环测试，替换后核对运行程序摘要、账号和业务数据计数、发信限流计数。
- 外部验证覆盖 TLS 1.3、Hello、Ping、个人和群资料能力、未登录请求拒绝。未在生产环境注册、修改资料或发送邮件。邮件上限仍为累计 100 次尝试，详见[邮件说明](Email.md#累计发送上限)。

## 维护与回退

用 `systemctl is-active ripple-email`、`ss -ltn 'sport = :7444'` 和[连接探测](Connection.md)核对运行状态。正式库和附件目录必须成对维护，避免输出服务环境变量或会话数据。新版本上线前备份程序、数据库和附件，保管好已有密钥。

若需回退本轮程序，先核对当前写入及备份版本，再停止正式服务、恢复原程序及其属主和权限、重新启动并检查连接和主要功能。0011 为新增表，回退程序时保留新增表及数据。不要直接用旧库覆盖部署后的用户数据。无需恢复已关闭的 7443。
