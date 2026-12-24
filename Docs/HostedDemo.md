# 共享主机上的双账号演示

该服务仅供受邀测试人员验证 Alice、Bob 私聊。使用独立 Linux 账号、MySQL 库、媒体目录和 TLS 签发机构。它与本机演示、[邮箱账号](Email.md)相互独立。请使用合成数据。服务端的消息和附件仍以未加密形式保存，取得某个演示账号的访问权就能看到该账号的历史。

## 连接和登录

2026-12-24 晚已部署 `9e004a8` 的 [演示服务](../Server/src/demo.rs)。Alice 和 Bob 共用固定测试码，仍须先开启对应账号的 SSH 接收终端，再由客户端申请验证。终端只接收下一次请求。固定码是公开的测试数据，请将入站规则限制到受信任的测试网络。

1. 仅对测试网络放行入站 TCP 7443，不对外开放 MySQL。确认实例所在网络的访问规则允许测试设备。云端规则和系统防火墙分别生效。参考[轻量服务器防火墙](https://cloud.tencent.com/document/product/1207/44577/)及[云服务器安全组](https://cloud.tencent.com/document/product/213/112610)。
2. 全新安装的 Android 使用[默认地址](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/connection/ServerAddresses.kt)和[配套公开 CA](../Client_Android/app/src/main/res/raw/demo_ca.crt)。无需手动导入证书。旧配置及手动导入的 CA 保留，切换服务器见 [Android 设置](Android.md#调试入口与会话边界)。只在 Ripple 内信任该 CA。
3. 管理员使用交互式 SSH 终端，确认测试者和所选账号。手机默认选择 Alice。管理员先执行下面的命令，看到 Ready 后再让手机申请验证码。

```sh
sudo -u ripple-demo /usr/local/bin/ripple-code Alice
```

4. 终端最长等候 120 秒，只接收一次申请。测试者要在原连接上于 75 秒内输入。未开启接收终端、选错账号或接收超时均不能登录。重新申请前等候 5 秒，并重新执行命令。不要把验证码放入命令行、录屏或日志。
5. Windows 从仓库根目录双击 [launch_client_remote.cmd](../launch_client_remote.cmd)，手机用 Alice 时电脑选 Bob。按启动器提示，在服务器 SSH 终端执行 `sudo -u ripple-demo /usr/local/bin/ripple-code Bob`，看到 Ready 后回到电脑的 CLI 窗口按回车申请验证码。远程启动器使用与 Android 相同的公开 CA，不需要在电脑启动本机服务。以下两条命令分别用于免登录探测和直接选定 Bob。

```powershell
.\launch_client_remote.cmd probe
.\launch_client_remote.cmd Bob
```

## 客户端版本

2026-12-24 的升级保留了既有会话和消息。旧客户端不识别回执和删除事件，演示服务会在 Hello 时拒绝。请使用同一轮构建的 APK 和 CLI。运行 `launch_client_remote.cmd probe` 应看到 `Message events true | Profiles true`。该操作不申请验证码。修改昵称不会更改 SSH 接收命令中的 Alice 和 Bob 账号名。

## 服务和维护

- 2026-12-24 晚部署的 Linux x86-64 Release 程序 SHA-256 为 `04856e9498b09c3c1c5a0877411c7574ffb2b41c5f7087a23661260fe960197d`。上版程序和接收脚本分别保存在 `/opt/ripple-demo/ripple-server.pre-9e004a8` 和 `/usr/local/bin/ripple-code.pre-9e004a8`。若需回滚本次升级，先核实当前版本没有再次更新，使用保留原属主和权限的副本原子替换两份文件，只重启 `ripple-demo`，复测 TLS、Hello、Ping 和登录。上版演示使用随机码。
- [systemd 单元](../Server/deploy/ripple-demo.service)使用独立非交互账号 `ripple-demo`。程序路径为 `/opt/ripple-demo/ripple-server`。服务开机启动，异常退出后重试。通过 `systemctl is-active ripple-demo` 和 `systemctl is-enabled ripple-demo` 检查状态。维护时只操作本单元，不重启共享的 MySQL、Nginx 或其他站点。
- [接收脚本](../Server/deploy/ripple-code.py)安装为 `/usr/local/bin/ripple-code`。服务校验运行目录归属及权限。每个账号一个本机 Unix 数据报套接字。没有监听者时返回服务不可用，不回退到标准错误流，不把验证码写进文件。服务重启后需重新启动接收脚本。
- 演示库已应用 [0001 到 0005](../Server/migrations/mysql/)，包含逐条回执、本账号删除、作者撤回、昵称和头像，仅授予本机运行账户所需的表权限。数据库环境文件只允许 root 读取。签发密钥只允许 root 读取，服务只读取叶证书及其私钥、独立的会话密钥。备份或恢复时停用演示单元，将演示数据库与 `/var/lib/ripple-demo/media` 配对保存，密钥单独保管。
- 首次部署的叶证书到期日为 2027-12-24（UTC）。提前用同一 CA 续签，核对 IP SAN、用途及私钥匹配后只重启演示服务。更换根 CA 或地址时同步更新客户端。TLS 探测必须验证证书，不要关闭校验。
- 停止测试可执行 `sudo systemctl disable --now ripple-demo`，并撤销专用入站规则。保留独立数据库、密钥和附件供后续恢复。正式邮箱服务有单独的账户和配置，不能复用演示库。
