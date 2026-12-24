# 邮箱验证码与会话恢复

本阶段提前开发邮箱登录。正式账号和 Alice、Bob 演示账号使用两个互斥的服务端入口。邮箱模式只提供登录、个人资料、会话恢复、刷新和退出。新账号暂无好友，会话列表为空。不要把正式用户映射到任一演示账号。

## 发信服务

使用腾讯云 SES 的 [SendEmail](https://cloud.tencent.com/document/api/1288/51034) 接口，发信请求从服务端经 HTTPS 发出。无需在主机上开放 SMTP 端口。腾讯云对个人用户的 SMTP 开通时间有限制，见 [SMTP 说明](https://cloud.tencent.com/document/product/1288/65749)。

1. 在邮件推送控制台选择发信地域，新增由自己管理的独立发信子域名。按该域名的[验证清单](https://cloud.tencent.com/document/product/1288/55191)在 DNS 服务商处添加记录。不要覆盖现有网站或主域名的记录。记录值以对应账号控制台为准，尤其是 DKIM。
2. 在同一个地域配置发件地址，按[模板说明](https://cloud.tencent.com/document/product/1288/55193)提交 [纯文本模板](../Server/mail/template.txt)。模板只有一个变量 `{{code}}`，审核通过后使用数字模板 ID。
3. 使用仅允许 `ses:SendEmail` 的专用 CAM 凭据。凭据、数据库连接串和应用密钥分别保管，不能写进源码、交接、日志或命令行参数。
4. 为服务账号准备私有 Python 环境，按 [requirements.txt](../Server/mail/requirements.txt) 安装 SDK。通过服务进程的 `RIPPLE_SES_CONFIG` 指向受保护的 JSON 文件。字段为 `secret_id`、`secret_key`、`region`、`from_email`、`template_id`。地区为 `ap-guangzhou` 或 `ap-hongkong`，模板 ID 为正整数。
5. [Linux 配置工具](../Server/mail/configure_ses.py) 适用于已准备好独立服务用户及路径的环境。通过交互式终端输入配置，敏感字段隐藏输入。工具先以服务账号执行离线检查，再原子替换配置。离线检查不验证云端授权或实际送达。

在已准备好的 Linux 环境中运行以下命令。依次填写地域、已验证的完整发件地址、已审核的模板 ID、SecretId、SecretKey。成功后配置写入 `/etc/ripple/ses.json`。此命令不启动服务，也不发信。

```sh
sudo /opt/ripple/venv/bin/python -I -B /opt/ripple/mail/configure_ses.py
```

## 服务端

- 新建独立 MySQL 8.4 库，执行 [0003_email_auth.sql](../Server/migrations/mysql/0003_email_auth.sql)。邮箱模式仅需此文件。使用本机低权限账号。应用密钥标识表需 SELECT、INSERT、UPDATE，账号表需 SELECT、INSERT，验证码和限流表需 SELECT、INSERT、UPDATE、DELETE，会话表需 SELECT、INSERT、DELETE。
- 按 [数据库说明](Database.md#初始化与启动) 设置 `RIPPLE_MYSQL_URL`。设置 `RIPPLE_AUTH_KEY_FILE` 指向持久的 32 字节随机二进制密钥，单独受控备份。密钥丢失后不能通过重新生成恢复原有数据。首次启动将校验值写入库，后续不匹配则拒绝启动。
- `RIPPLE_SES_PYTHON` 指向专用 Python 解释器，`RIPPLE_SES_SCRIPT` 指向 [send_code.py](../Server/mail/send_code.py)。两者和配置文件均使用绝对路径。限制服务账号对解释器、脚本和配置的写权限。启动时只调用 `--check`，不会发信。
- 在常规 TLS 启动参数后追加 `--email`。不能与 `--demo`、`--mysql` 或 `--media-dir` 同用。邮箱入口固定使用 MySQL。双账号聊天继续用 [原启动脚本](../launch_server.cmd)。如需让演示 Android 会话跨服务重启恢复，给演示库也执行 0003，另设专用的 `RIPPLE_AUTH_KEY_FILE`，并使用 MySQL 模式。不要和正式库混用密钥或表。
- 首次校验成功自动注册。已注册邮箱复用原用户 ID。按账号和平台分别保留一份会话。Android 访问凭据有效期 15 分钟，刷新凭据有效期 30 天。Windows CLI 登录核验资料后主动退出。服务端在确认事务提交后才响应，重试使用原操作 ID。
- 邮箱统一去除首尾空白并转小写，仅接受单个 ASCII 地址。验证码 6 位，5 分钟内有效，最多 5 次错误尝试，60 秒后可重新发送。同一地址每小时最多 6 次，设备每小时 10 次，来源 IP 每 10 分钟 30 次，全局每 10 分钟 120 次。失败的发送也占限额。上线前应根据真实流量复核限制。
- 数据库保存带密钥的邮箱索引、验证码校验值和令牌索引。邮箱和会话记录采用 AES-256-GCM，密钥与 TLS 分离。邮件脚本通过标准输入接收单个收件人和验证码，禁止把脚本输入、输出和数据库错误写入日志。云端受理后才允许验证。

## 客户端与本地验证

Android 全新安装时预选[远程演示账号](HostedDemo.md)。要使用邮箱登录，先在调试页配置启用 `--email` 的服务地址和可信 CA，再于登录页选择邮箱、申请验证码并输入收到的 6 位数字。Windows 终端使用下列命令，交互输入邮箱和验证码。

```powershell
.\target\release\ripple-cli.exe login --server 127.0.0.1:7443 --ca .\ca.pem
```

在 Windows 上使用隔离的空白 `*_test` 库，应用 0003 并只向测试进程注入回环地址的 `RIPPLE_MYSQL_URL`。构建 Release 后，使用可运行 [私聊回归测试](Database.md#本机回归测试) 的 Python 环境执行以下命令。

```powershell
python -I -B Server/mail/test_send_code.py
python -B tools/check_email.py --replacement
```

第二个脚本使用临时应用密钥和本机收件模拟程序，无需云端凭据。`--replacement` 会等过一次真实冷却期，检查原账号再次登录时替换旧平台会话。测试只终止自己创建的服务，保留合成数据库记录。再次运行需用新的空白测试库。正式投递、真机登录、跨账号聊天和生产负载需另行验证。
