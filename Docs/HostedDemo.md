# 共享主机上的双账号演示

该服务仅供受邀测试人员验证 Alice、Bob 私聊和[开放群聊](Groups.md)。使用独立 Linux 账号、MySQL 库、媒体目录和 TLS 签发机构。它与本机演示、[邮箱账号](Email.md)相互独立。请使用合成数据。服务端的消息和附件仍以未加密形式保存，取得某个演示账号的访问权就能看到该账号的历史。

## 连接和登录

2026-12-25 已部署支持固定码直接登录的[演示服务](../Server/src/demo.rs)，仅演示单元启用 `--demo --demo-direct`。能连到演示端口且知道公开测试码的人均可登录、阅读或删除演示消息。请限制入站来源，不要在演示环境发送私人内容。

1. 仅对测试网络放行入站 TCP 7443，不对外开放 MySQL。确认实例所在网络的访问规则允许测试设备。云端规则和系统防火墙分别生效。参考[轻量服务器防火墙](https://cloud.tencent.com/document/product/1207/44577/)及[云服务器安全组](https://cloud.tencent.com/document/product/213/112610)。
2. 全新安装的 Android 使用[默认地址](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/connection/ServerAddresses.kt)和[配套公开 CA](../Client_Android/app/src/main/res/raw/demo_ca.crt)。无需手动导入证书。旧配置及手动导入的 CA 保留，切换服务器见 [Android 设置](Android.md#调试入口与会话边界)。只在 Ripple 内信任该 CA。
3. Android 选 Alice 或 Bob，点「获取验证码」，在原连接上于 75 秒内输入固定演示码。最多可尝试 3 次，重新申请需等 5 秒。无需开启 SSH 接收窗口，也不会发信。旧客户端若显示等待管理员的提示，仍可直接申请。
4. Windows 双击 [launch_client_remote.cmd](../launch_client_remote.cmd)，选择账号后按提示输入固定演示码。手机使用 Alice 时电脑可选 Bob。以下两条命令分别用于免登录探测和直接选定 Bob。

```powershell
.\launch_client_remote.cmd probe
.\launch_client_remote.cmd Bob
```

## 客户端版本

2026-12-24 的升级保留了既有会话和消息。旧客户端不识别回执和删除事件，演示服务会在 Hello 时拒绝。请使用同一轮构建的 APK 和 CLI。运行 `launch_client_remote.cmd probe` 应看到 `Message events true | Profiles true`。该操作不申请验证码。修改昵称不会更改 Alice 和 Bob 的登录账号名。

## 服务和维护

- 2026-12-25 17:52（北京时间）上线邮箱附件功能。仅在邮箱库应用 [0002](../Server/migrations/mysql/0002_files.sql)。[服务配置](../Server/deploy/ripple-email.service.d/50-media.conf) 指定 `/var/lib/ripple/email-media`，已验证目录权限 0700 和独占锁。运行程序 SHA-256 为 `94cfdb0b3df91fa8e133e9feadcdf2508c703de9ddbe58298871d95dc08aec87`，上一版保留于 `/opt/ripple/ripple-server.previous-5bbce5be40eb`。账号、会话、联系人、消息及发信计数不变。两端口通过 TLS、Hello、Ping，未登录请求会话列表、订阅、上传及下载均被拒绝。演示服务、MySQL 和 Nginx 未重启。
- 2026-12-25 17:38（北京时间）只在邮箱库应用 0001、0004 和 0010，新增五张私聊表并按表授权。邮箱服务 Linux Release SHA-256 为 `5bbce5be40eb734f1814e1fec264763872052d361d2c89466acb82169c379f86`，上版保留于 `/opt/ripple/ripple-server.previous-cdfc760536ee`。账号、会话、联系人数量及发信计数一致。7443、7444 各自通过 TLS 1.3、Hello 和 Ping。未登录访问会话列表、订阅联系人均被拒绝。演示服务、Nginx 和 MySQL 未重启。
- 2026-12-25 17:01（北京时间）已核验[邮箱服务](Email.md#按用户-id-查找与申请)的联系人查询版本。仅原子替换并重启 `ripple-email`。运行中的 Linux x86-64 程序与本机验证的 Release 一致，SHA-256 为 `cdfc760536eee2b820504f01b80b07744101c2bcef0f0c4b0ad06eec58688a3c`。上一版程序保留于 `/opt/ripple/ripple-server.previous-1ba3b2cde5ea`。未执行数据库变更。7443 和 7444 分别使用配套 CA 通过 TLS 1.3、Hello 和 Ping。邮箱服务拒绝未登录的 FindUser、ListContacts。发信计数仍为 7，演示服务、MySQL 与 Nginx 的进程均未更换。
- 2026-12-25 15:33（北京时间）分别给演示库和邮箱库应用 [0009](../Server/migrations/mysql/0009_group_profiles.sql)，逐个重启两套 Ripple 服务。均已核验运行中的 Linux x86-64 Release，SHA-256 为 `1ba3b2cde5ea7cfacec4ac2cfa3dcbb06bc8ac0b7bd1213515fc8989deed548d`。7443、7444 通过 TLS 1.3、Hello 群资料能力、Ping 与未登录读取群资料拒绝检查。共享 MySQL、Nginx 未重启，发信计数未变化。此次按要求未备份，没有删表或清理数据，未在公网创建群、发消息或发信。
- 下列备份对应各自的旧版本，不能作为本次升级的快照。回退群资料功能时可保留新增列，邮箱服务必须继续使用支持 0008 的密码登录版本。
- 2026-12-25 11:59（北京时间）部署群聊版 Linux x86-64 Release。邮箱服务随后单独[升级并重置邮箱账号](Email.md)。群聊版程序 SHA-256 为 `4d48c3b046ed99bdce252df82a624417b9c6fe255990d508b396dabb91bb4e16`。演示库新增 5 张群表，[邮箱库](Email.md)另增 2 张联系人表。已核对 12 张表及运行账号权限，原消息、附件、邮箱账号和会话数量不变。两个端口已通过 TLS 1.3、Hello 和 Ping 检查。未登录时群列表和邮箱联系人列表均返回鉴权错误。此次未在公网创建测试群或发送邮件。
- 11:59 版本升级前的备份位于服务器的 `/var/backups/ripple/groups-20261225T035953Z/`，目录仅 root 可访问。回滚前核对运行版本并执行 `sha256sum -c SHA256SUMS`。按服务将 `ripple-demo.previous` 或 `ripple-email.previous` 保留权限原子替换回原路径，只重启对应单元并复测。此次为新增表，回退程序时保留新表和数据，不覆盖现库。仅灾难恢复时才考虑配对还原库与附件，并先保存升级后的写入。
- 此前固定码版 Linux x86-64 Release SHA-256 为 `cce4e49e9134ea55e9f6694dc64ef75973588a30a49ac14e3cdddcfa78607eaf`。部署前核实旧版程序及单元，备份为 `/opt/ripple-demo/ripple-server.pre-direct-20261225` 和 `/etc/systemd/system/ripple-demo.service.pre-direct-20261225`。回滚前确认仍为本版，保留权限将两份备份原子替换回各自的原路径，执行 `sudo systemctl daemon-reload` 与 `sudo systemctl restart ripple-demo`，复测 TLS、Hello、Ping 和登录。上版程序要求开启接收窗口。
- [systemd 单元](../Server/deploy/ripple-demo.service)使用独立非交互账号 `ripple-demo`。程序路径为 `/opt/ripple-demo/ripple-server`。服务开机启动，异常退出后重试。通过 `systemctl is-active ripple-demo` 和 `systemctl is-enabled ripple-demo` 检查状态。维护时只操作本单元，不重启共享的 MySQL、Nginx 或其他站点。
- 可选的人工确认模式需移除 `--demo-direct` 并设置 `RIPPLE_DEMO_CODE_DIR=/run/ripple-demo`，两项同时存在时拒绝启动。仅该模式使用[接收脚本](../Server/deploy/ripple-code.py)在服务器本机按账号接收一次请求。直接登录模式不发送或记录演示码。
- 演示库已应用 [0001 到 0006、0009](../Server/migrations/mysql/)，包含逐条回执、本账号删除、作者撤回、昵称、头像和群聊，仅授予本机运行账户所需的表权限。数据库环境文件只允许 root 读取。签发密钥只允许 root 读取，服务只读取叶证书及其私钥、独立的会话密钥。备份或恢复时停用演示单元，将演示数据库与 `/var/lib/ripple-demo/media` 配对保存，密钥单独保管。
- 首次部署的叶证书到期日为 2027-12-24（UTC）。提前用同一 CA 续签，核对 IP SAN、用途及私钥匹配后只重启演示服务。更换根 CA 或地址时同步更新客户端。TLS 探测必须验证证书，不要关闭校验。
- 停止测试可执行 `sudo systemctl disable --now ripple-demo`，并撤销专用入站规则。保留独立数据库、密钥和附件供后续恢复。正式邮箱服务有单独的账户和配置，不能复用演示库。
