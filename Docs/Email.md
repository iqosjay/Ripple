# 邮箱注册、密码登录与会话恢复

Android 和 Windows CLI 共用独立邮箱服务。用户在注册页输入邮箱、两次密码和邮件中的验证码。注册成功后返回登录页，回填邮箱和密码，点一次登录才创建会话。已有账号只使用邮箱和密码登录。验证码不能登录、重置密码或接管已有账号。注册、登录和续期均经 TLS 传输。演示账号仍走单独的演示服务。

### 按用户 ID 查找与申请

已登录用户可调用 [FindUser](../Protocol/ripple/v1/user.proto)，按单个公开 ID 精确查询，返回公开 User，不返回邮箱。每个发起账号每分钟最多查询 30 次，包含未找到的有效号码，独立于发信和登录计数。Android 手动搜索与个人扫码使用同一接口。此项改动沿用现有协议和表结构。云端邮箱服务已支持该查询。

[Windows 终端](../Client_Windows/README.md#邮箱账号)与 Android 共用联系人申请协议。只有收件人可以决定申请，传输时使用 64 位申请 ID 并显式指定同意或拒绝。申请待处理时无法收发私聊。双方成为好友后可以收发多行文字、图片、语音和视频，按消息上报已读。

### 2026-12-25 邮箱服务切换

17:38 和 17:52（北京时间）分两次上线好友私聊和媒体存储。[部署记录](HostedDemo.md#服务和维护)包含运行程序摘要及上一版位置。两次更新均保留邮箱账号、会话和既有业务数据。

17:01（北京时间）已核验云端 `ripple-email` 联系人搜索版本，运行程序摘要见[部署记录](HostedDemo.md#服务和维护)。按内置 CA 验证 7444 的 TLS 连接、Hello、Ping 及未登录时查询用户和联系人被拒绝。已登录查询、限流和申请审批在本机隔离库验证。本轮未使用真实账号、发送邮件或修改数据库。

15:33（北京时间）与演示服务分别升级[群资料](HostedDemo.md#服务和维护)，邮箱库追加 0009，未重置用户、会话或发信计数。当前二进制摘要见部署记录。

14:51（北京时间）仅更新了云端 `ripple-email` 及发信脚本。旧邮箱测试账号及关联会话、联系人和群数据已按要求清理，原 ID 序列、密钥、限流记录和发信额度保留。旧用户需要用新版客户端重新注册。演示库与独立的 7443 服务不受影响。

- 14:51 部署的 Linux x86-64 服务程序 SHA-256 为 `50465dba200b5c6fbc378b332229e3b21f4518af7eb4165599c381be0e9f6547`。服务端仅在 7444 启用新邮箱认证，已核对旧接口拒绝、TLS、Hello、Ping、未登录权限和 CLI 入口。本轮未发真实邮件，发信次数在切换前后均为 4/100。实时用量以[计数文件](#累计发送上限)为准。
- 旧邮箱库、服务程序及发信脚本的已校验备份在服务器 `/var/backups/ripple/email-password-20261225T065133Z/`，仅 root 可读。若需回滚，先停邮箱服务，另存新写入并核验备份摘要。旧版程序和脚本须搭配旧版邮箱库，先在隔离库验证，再切回。恢复旧备份将恢复已清理的账号，且不含切换后的新注册记录。不要覆盖累计用量文件或演示库。
- 发信主题已标明注册用途。腾讯云已审核的旧正文仍含登录措辞。[注册模板](../Server/mail/template.txt)需另行提交审核，通过后再更新服务器上的模板配置。

## 使用范围

邮箱账号支持个人资料、会话恢复、刷新、退出、[群聊](Groups.md)与按 ID 申请联系人。初始联系人列表为空。好友私聊、账号和群聊均与演示服务隔离。

## 好友私聊与媒体

- Android 从「+ → 联系人」打开好友资料，点底部「发送消息」。Windows 邮箱版按 F3 选择好友，Enter 打开会话。两端均可发送文字、图片、音频和视频。Windows 用 Ctrl+O 选择文件，F6 选择附件，Enter 在使用默认程序前确认。
- 建库脚本及权限见[邮箱好友私聊存储](Database.md#邮箱好友私聊)。只允许双方都有已通过的联系人关系时发消息和读历史。每个文件分块下载请求都要提供可见的原消息键，撤回后无法再通过那条消息下载。服务端不清除已经下载到设备的副本。
- 邮箱服务使用独立的绝对路径 `RIPPLE_EMAIL_MEDIA_DIR`，云端通过 [50-media.conf](../Server/deploy/ripple-email.service.d/50-media.conf) 设置。运行用户必须可读写目录，限制其他用户访问。单个文件上限 16 MiB。当前邮箱库全部账号共用 128 MiB 预留空间，已完成上传的对象尚无自动回收机制。消息正文和附件由服务端保存，适合小范围受邀测试。
- 本机联调使用测试账号、模拟发信程序和独立附件目录。线上探测只做连接和未登录权限检查。

## 联系人与群聊

在邮箱专用库完成 0003 后，另行应用 [0006 群聊](../Server/migrations/mysql/0006_groups.sql) 和 [0007 联系人](../Server/migrations/mysql/0007_email_contacts.sql)。运行账号需对 `ripple_contact_locks`、`ripple_contacts` 拥有 SELECT、INSERT、UPDATE，群表授权见[群聊](Groups.md)。云端还已应用 0008 及 [0009 群资料](../Server/migrations/mysql/0009_group_profiles.sql)。授权沿用原群表权限。详见[部署与回滚](HostedDemo.md#服务和维护)。

- 添加联系人使用 `RequestContact` 提交对方用户 ID。`ListContacts` 只返回本人相关的待处理和已接受关系，合计上限 128 条。联系人公开资料只含 ID 和默认公开昵称。每对账号同时只允许一条有效关系，接收人才能通过 `DecideContact` 作出决定。拒绝后允许再次申请。暂不支持删除联系人。
- 本机隔离库可以用 `python -B tools/check_email.py --binaries target/debug --social-only` 验证两账号注册、联系人申请与审批、建群加群、在线通知与历史。沿用下文的本机测试环境和邮件替身，测试不调用真实发信接口。

## 开通前需要准备什么

1. 在[腾讯云邮件推送控制台](https://console.cloud.tencent.com/ses)开通服务，选择广州或中国香港。确认有可管理 DNS 的域名。推荐单独使用 `mail.example.com` 这样的发信子域，避免影响网站和原有邮件。按[邮件配置](https://cloud.tencent.com/document/product/1288/47454)核对 MX、SPF、DKIM 和 DMARC，记录值以该账号控制台为准。
2. 在同一地域完成发信地址配置和纯文本模板审核。可供联调的信息是地域、验证通过的发件地址和数字模板 ID。另选一个自己能收信的测试邮箱，明确允许投递后再测试。无需在聊天里提供服务器密码、云密钥或验证码。
3. 按[邮件推送接口权限](https://cloud.tencent.com/document/product/598/70009)为发信服务单独授权。管理员在服务器的交互终端录入密钥，见下文。云端保留原演示入口，另起邮箱服务使用独立端口、数据库和应用密钥。

实际验收从申请验证码开始，检查收件箱和垃圾邮件，使用收到的验证码在客户端完成首次注册和再次登录。API 返回消息 ID 只能说明服务已受理。邮箱账号已支持好友申请、审批、好友私聊和群聊。

### DNSPod 验证排查

广州地域使用 2048 位 DKIM 时，若发信域名为 `mail.example.com`，在 `example.com` 下配置的 TXT 主机记录是 `qcloudgz2048._domainkey.mail`。其他地域、密钥长度和子域按[腾讯云验证说明](https://cloud.tencent.com/document/faq/1288/60652)和控制台显示填写。

本次导入的 ZONE 文件把长 TXT 写成了两个相邻的引号段，本地解析能还原完整值，导入后公网只返回第一段。请在 DNSPod 的同一条记录中粘贴控制台复制的完整单行值，不加外层引号。若已存在该记录，修改记录值即可。查询公网 TXT 时先按顺序拼接同一条记录内的字符串，再与控制台逐字比较。不要把不同 TXT 记录拼在一起。四项记录均匹配后，回到相同地域的邮件推送控制台提交验证。

## 发信服务

使用腾讯云 SES 的 [SendEmail](https://cloud.tencent.com/document/api/1288/51034) 接口，发信请求从服务端经 HTTPS 发出。无需在主机上开放 SMTP 端口。腾讯云对个人用户的 SMTP 开通时间有限制，见 [SMTP 说明](https://cloud.tencent.com/document/product/1288/65749)。

1. 在邮件推送控制台选择发信地域，新增由自己管理的独立发信子域名。按该域名的[验证清单](https://cloud.tencent.com/document/product/1288/55191)在 DNS 服务商处添加记录。不要覆盖现有网站或主域名的记录。记录值以对应账号控制台为准，尤其是 DKIM。
2. 在同一个地域配置发件地址，按[模板说明](https://cloud.tencent.com/document/product/1288/55193)提交 [纯文本模板](../Server/mail/template.txt)。模板只有一个变量 `{{code}}`，审核通过后使用数字模板 ID。
3. 使用仅允许 `ses:SendEmail` 的专用 CAM 凭据。凭据、数据库连接串和应用密钥分别保管，不能写进源码、交接、日志或命令行参数。
4. 为服务账号准备私有 Python 环境，按 [requirements.txt](../Server/mail/requirements.txt) 安装 SDK。通过服务进程的 `RIPPLE_SES_CONFIG` 指向受保护的 JSON 文件。字段为 `secret_id`、`secret_key`、`region`、`from_email`、`template_id`。地区为 `ap-guangzhou` 或 `ap-hongkong`，模板 ID 为正整数。
5. [Linux 配置工具](../Server/mail/configure_ses.py) 适用于已准备好独立服务用户及路径的环境。通过交互式终端输入配置，敏感字段隐藏输入。工具先以服务账号执行离线检查，再原子替换配置。离线检查不验证云端授权或实际送达。

### 配置发信子用户

1. 在 [CAM 策略](https://console.cloud.tencent.com/cam/policy) 选择「新建自定义策略」→「按策略语法创建」→「空白模板」。可将策略命名为 `RippleSendEmail`，粘贴下方 JSON 并保存。腾讯云将 [SendEmail](https://cloud.tencent.com/document/product/598/70009) 列为操作级接口，资源使用 `*`，仅允许单封发信操作。
2. 在 [CAM 用户列表](https://console.cloud.tencent.com/cam) 选择「新建用户」→「自定义创建」→「可访问资源并接收消息」。选择「仅用于接收消息」的用户无法调用发信接口。详见[新建子用户](https://cloud.tencent.com/document/product/598/13674)。
3. 用户名可填 `ripple-mail`。仅启用编程访问，关闭控制台登录，只关联刚创建的策略。若还没有密钥，在该子用户的「API 密钥」页新建一对。密钥只在自己的安全终端录入，不要截屏或发到聊天里。

```json
{
  "version": "2.0",
  "statement": [
    {
      "effect": "allow",
      "action": ["ses:SendEmail"],
      "resource": ["*"]
    }
  ]
}
```

### 在服务器上录入配置

先安装 [send_code.py](../Server/mail/send_code.py) 及 SDK。**只有全新部署时**才创建累计发送计数，已有计数文件时初始化会失败。升级和重启不得重建或覆盖计数文件。

```sh
sudo install -d -m 0700 -o ripple -g ripple /var/lib/ripple
sudo -u ripple /opt/ripple/venv/bin/python -I -B /opt/ripple/mail/send_code.py --init-budget
```

在已准备好的 Linux 环境中运行以下命令。依次填写地域、已验证的完整发件地址、已审核的模板 ID、SecretId、SecretKey。后两项输入时不回显。看到 `Local configuration checked and saved` 表示配置已通过离线检查并写入 `/etc/ripple/ses.json`。此命令不启动服务，也不发信。

```sh
sudo /opt/ripple/venv/bin/python -I -B /opt/ripple/mail/configure_ses.py
```

### 独立服务与上线检查

2026-12-24 已确认广州地域的发信域名、地址和「涟音 Ripple 登录验证码」模板，模板已通过审核。保留四条 DNS 记录。已通过交互工具保存 SES 配置，文件属主和权限为 `root:ripple 0640`。部署配置和凭据勿写入本仓库。

已通过 TLS 1.3、证书链和 IP 校验、Hello 及 Ping。北京时间 22:08 和 22:09 通过服务器回环地址各发一封。启用累计上限后，22:37 经公网 `139.155.144.91:7444` 调用一次 `SendEmailCode`。三封均由收件人确认进入 Gmail 主收件箱。公网申请后计数从 0 增至 1。未提交验证码、注册账号或创建登录会话。

[ripple-email.service](../Server/deploy/ripple-email.service) 使用独立的 `ripple` 用户、MySQL 库、认证密钥、TLS 证书和程序副本，不占用双账号演示服务的 7443 端口。默认仅在服务器的 `127.0.0.1:7444` 受理 TLS 连接。部署要求如下。

1. 安装对应版本的服务端到 `/opt/ripple/ripple-server`，属主为 root，服务组为 ripple，权限为 0750。准备下文的数据库和环境变量，将环境配置保存在 root 独占的 `/etc/ripple/auth.env`。
2. 将服务证书和密钥置于 `/etc/ripple/server.pem`、`/etc/ripple/server.key`，只允许 root 和服务组读取。使用独立 CA 签发，客户端仅需对应的公开 CA。测试时校验证书的 IP SAN。签发私钥仅由管理员保管。
3. 将单元安装为 `/etc/systemd/system/ripple-email.service`，执行 `sudo systemctl daemon-reload`。先用上面的交互工具配置 SES。缺少配置文件时 systemd 将跳过启动。配置完成后执行 `sudo systemctl start ripple-email`，再执行 `systemctl is-active ripple-email`。独立单元无需重启原演示服务或共享数据库。
4. 先验证 TLS、Hello 和 Ping。经许可后从注册页或 CLI 申请一次验证码，由收件人通过原客户端完成注册。核对到达情况后再决定是否开机启动和开放测试网络。回环监听无法供手机直接连接。

### 公网监听与停用

本次部署按要求允许全部 IPv4 来源访问 TCP 7444。云防火墙放行该端口，主机通过 [systemd 覆盖配置](../Server/deploy/ripple-email.service.d/90-public-ipv4.conf) 监听 `0.0.0.0:7444`。配置重启后保留，服务未启用开机自启。基础单元仍默认仅监听回环地址。演示服务 7443 单独运行。

确认 TLS 证书 IP、累计计数和访问范围后，才在需要对外提供服务的主机上安装该覆盖文件。下列命令从仓库根目录执行。

```sh
sudo install -D -m 0644 Server/deploy/ripple-email.service.d/90-public-ipv4.conf /etc/systemd/system/ripple-email.service.d/90-public-ipv4.conf
sudo systemctl daemon-reload
sudo systemctl restart ripple-email
systemctl is-active ripple-email ripple-demo
ss -ltn 'sport = :7444'
```

- **暂停邮箱服务**时，执行 `sudo systemctl stop ripple-email`，并关闭腾讯云防火墙的 TCP 7444 入站规则。不会撤销已被云端受理的邮件。若怀疑发信密钥泄露，还要在 [CAM](https://cloud.tencent.com/document/product/598/37140) 禁用对应密钥。
- **恢复仅本机访问**时，撤销 7444 入站规则，仅移除上方安装的 `90-public-ipv4.conf`，重新加载 systemd 并重启邮箱服务，核实仅监听 `127.0.0.1:7444`。保留计数文件、证书和数据库。

### 累计发送上限

[发信脚本](../Server/mail/send_code.py) 通过 `/var/lib/ripple/ses-budget.sqlite3` 记录本机全部收件人共用的 **100 次**发送尝试。SDK 调用前先在事务内扣减一次可用额度，超时和发送失败也占一次，重启、跨天都不重置。限额耗尽或计数文件异常时不再请求 SES。离线检查不占额度，也不会因额度用完而阻止已有会话恢复。计数只保存已用次数，不含邮箱或验证码。

```sh
sudo -u ripple /usr/bin/python3 -I -B -c 'import sqlite3; print(sqlite3.connect("file:/var/lib/ripple/ses-budget.sqlite3?mode=ro", uri=True).execute("SELECT used FROM budget WHERE id = 1").fetchone()[0])'
```

此限制仅覆盖经过该脚本和同一计数文件的请求。它无法阻止他人耗尽额度或持密钥直接调用 SES。腾讯云的[域名日发信上限](https://cloud.tencent.com/document/product/1288/77252)与[计费规则](https://cloud.tencent.com/document/product/1288/47930)独立计算。新增实例、迁移或从备份恢复时应先核对累计用量，避免重复发放额度。

### Android 真机联调

1. 使用[内置服务](Android.md#调试入口与会话边界)时，如已登录演示账号，先从侧栏退出。在登录页选择「使用邮箱登录」，确认显示 `139.155.144.91:7444`。无需手动导入证书或安装系统 CA。自定义地址或手动导入的 CA 会保留，需在调试页自行配置。
2. 点「注册」，输入自己的邮箱和两次相同密码，申请验证码后在 5 分钟内用同一台手机完成注册。检查返回登录页后邮箱与密码已填好，点击「登录」。检查冷启动恢复、再次登录的账号一致性及主动退出。新账号暂无联系人，空列表符合预期。
3. 要回到演示模式，先退出邮箱账号，再在登录页切回演示账号并核对端口为 7443。按[演示登录说明](HostedDemo.md)重新登录。

## 服务端

- 新建独立 MySQL 8.4 库，执行 [0003_email_auth.sql](../Server/migrations/mysql/0003_email_auth.sql)。随后按[联系人与群聊](#联系人与群聊)执行 0006 和 0007，在空邮箱库执行 [0008_email_passwords.sql](../Server/migrations/mysql/0008_email_passwords.sql)，执行 [0009_group_profiles.sql](../Server/migrations/mysql/0009_group_profiles.sql) 后补齐[好友私聊表和附件目录](Database.md#邮箱好友私聊)。0008 只增加字段和约束，不清理旧数据，也不能为旧账号生成密码。使用本机低权限账号。应用密钥标识表需 SELECT、INSERT、UPDATE，账号表需 SELECT、INSERT，验证码和限流表需 SELECT、INSERT、UPDATE、DELETE，会话表需 SELECT、INSERT、DELETE。
- 按 [数据库说明](Database.md#初始化与启动) 设置 `RIPPLE_MYSQL_URL`。设置 `RIPPLE_AUTH_KEY_FILE` 指向持久的 32 字节随机二进制密钥，单独受控备份。密钥丢失后不能通过重新生成恢复原有数据。首次启动将校验值写入库，后续不匹配则拒绝启动。
- `RIPPLE_SES_PYTHON` 指向专用 Python 解释器，`RIPPLE_SES_SCRIPT` 指向 [send_code.py](../Server/mail/send_code.py)。两者和配置文件均使用绝对路径。限制服务账号对解释器、脚本和配置的写权限。启动时只调用 `--check`，不会发信。
- 在常规 TLS 启动参数后追加 `--email`。不能与 `--demo`、`--mysql` 或 `--media-dir` 同用。邮箱入口固定使用 MySQL。双账号聊天继续用 [原启动脚本](../launch_server.cmd)。如需让演示 Android 会话跨服务重启恢复，给演示库也执行 0003，另设专用的 `RIPPLE_AUTH_KEY_FILE`，并使用 MySQL 模式。不要和正式库混用密钥或表。
- 密码要求 15 至 128 个 Unicode 字符，不接受纯空白或控制字符。服务端使用带独立随机盐的 Argon2id 存储密码校验值，并限制并行校验数量。登录失败统一提示凭据有误。注册在事务内消费挑战并创建账号，相同操作重试需要核对原密码。登录按账号和平台分别保留一份会话，访问凭据有效期 15 分钟，刷新凭据有效期 30 天。
- 邮箱统一去除首尾空白并转小写，仅接受单个 ASCII 地址。验证码 6 位，5 分钟内有效，最多 5 次错误尝试，60 秒后可重新发送。同一地址每小时最多 6 次，设备每小时 10 次，来源 IP 每 10 分钟 30 次，全局每 10 分钟 120 次。失败的发送也占限额。上线前应根据真实流量复核限制。
- 数据库保存带密钥的邮箱索引、验证码校验值和令牌索引。邮箱和会话记录采用 AES-256-GCM，密钥与 TLS 分离。邮件脚本通过标准输入接收单个收件人和验证码，禁止把脚本输入、输出和数据库错误写入日志。云端受理后才允许验证。

## 客户端与本地验证

Android 全新安装时预选[远程演示账号](HostedDemo.md)。内置邮箱入口见[真机联调](#android-真机联调)。使用自建服务时在调试页配置启用 `--email` 的服务地址和可信 CA。Windows 运行 `launch_client_email.cmd`，按 R 注册，注册完成按 Enter 登录。Q 关闭并保留会话，L 退出登录。Windows 用户凭据由 DPAPI 保护，密码不落盘。连接自建邮箱服务时使用以下命令。

```powershell
.\target\release\ripple-cli.exe login --server 127.0.0.1:7444 --ca .\ca.pem
```

在 Windows 上使用隔离的空白 `*_test` 库，按顺序应用 0001、0002、0003、0004、0006、0007、0008、0009、0010 并只向测试进程注入回环地址的 `RIPPLE_MYSQL_URL`。构建 Release 后，使用可运行 [私聊回归测试](Database.md#本机回归测试) 的 Python 环境执行以下命令。

```powershell
python -I -B Server/mail/test_send_code.py
python -B tools/check_email.py --replacement
```

第二个脚本使用临时应用密钥和本机收件模拟程序，无需云端凭据。`--replacement` 会等过一次真实冷却期，检查注册重试、已注册账号保护、密码登录、同平台会话替换和 Windows CLI 冷启动恢复。测试只终止自己创建的服务，保留合成数据库记录。另用 `python -B tools/check_email.py --social-only` 验证两账号注册、精确查询和限流、Windows CLI 发起、拒绝和同意联系人申请、好友文字和三种附件的收发、历史、回执、删除和撤回、含头像和 256 个码点介绍的群聊、群消息通知和历史。每次运行均使用新的空白测试库。真机登录、跨账号聊天和生产负载需另行验证。
