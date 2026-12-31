# 连接与联调

Android、两个桌面端与两种 CLI 使用[共享 Rust 核心](../Client_Core/)通过 TCP、TLS 1.3 和 RL RPC 连接服务端。CLI 直接使用异步接口，Android 和桌面端在工作线程调用阻塞接口。[网页版](../Client_Web/)通过同源 [WSS](#websocket-握手约定) 连接同一 Rust 服务。六种客户端与服务端使用新的 RL Layer 1 基线。重置服务后需要更新客户端并重新注册。服务端调用云邮件服务的流程见[邮箱](Email.md)。

平台 1 至 5 沿用原生编号，Web 使用平台 6。[每个账号六端可同时登录，每个平台保留一个会话](Protocol.md#平台与登录名额)。不同浏览器共用一个 Web 名额。关闭网页后会话仍可恢复，需释放名额时请联网退出登录。实际发布范围见[部署记录](Deployment.md)。

## 使用内置服务

Android 默认使用内置地址和公开 CA。Windows CLI 可直接运行[官网](https://www.stupidxp.icu/ripple/#downloads)的 `ripple-email.exe` 或独立压缩包内的 `Ripple.exe`，或在源码构建后运行 [launch_client_email.cmd](../launch_client_email.cmd)。按 R 注册，注册后凭邮箱和密码登录。两位用户按 ID 互加好友，对方通过后即可私聊。Windows 终端按 F3 选联系人，Enter 聊天。Android 点侧栏头像改昵称或设置照片。

## 自建服务

1. 在工程根目录编译工作区。Cargo 自动运行 RL 编译器，构建命令为 `cargo build --release --locked --workspace`。服务端、CLI 和协议检查入口见[服务说明](../Server/README.md)。
2. 准备 [MySQL 8.4 数据库](Database.md#初始化与启动)、[认证与邮件环境](Email.md#服务端)、匹配服务地址 IP SAN 的证书和私钥。Windows 的 [launch_server.cmd](../launch_server.cmd) 从 `RIPPLE_TLS_CERT` 和 `RIPPLE_TLS_KEY` 读取证书及私钥路径，默认 `RIPPLE_BIND=127.0.0.1:7444`。测试手机连接时改为电脑的局域网地址并按需放行端口。
3. 从 Windows 使用下列命令验证。将回环地址和公开 CA 路径换成自己的值。`probe` 仅检查连接、证书和协议协商。

```powershell
.\target\release\ripple-cli.exe probe --server 127.0.0.1:7444 --ca .\ca.pem
.\target\release\ripple-cli.exe login --server 127.0.0.1:7444 --ca .\ca.pem
```

4. Android 在[调试页](Android.md#调试入口与会话边界)填写电脑的 IPv4 和端口，导入公开 CA，在同一局域网测试。[RippleCore.probe](../Client_Android/lib_core/src/main/java/com/roy/android/ripple/core/RippleCore.java) 由 [Rust JNI](../Client_Android/lib_core/rust/src/lib.rs) 直接处理，使用独立连接完成 Hello 和 Ping，探测过程不发送账号凭证。不要将服务器私钥交给客户端。连接失败按监听地址、主机防火墙、端口、证书信任、IP SAN 和系统时间依次排查。登录失败另查服务启动模式和会话状态。

## 隔离验证

推荐使用[一键隔离联调](../tools/check_rl.py)，在 Windows 上为每个套件新建独立实例和临时数据目录，结束后自动清理。见[验证命令](../Language/README.md#验证)。

[密文权限](../tools/check_e2ee.py)、[多端私聊](../tools/check_private.py)和[通话记录](../tools/check_calls.py)分别覆盖收件设备校验、六平台同时登录、两账号十二个会话的消息与附件收发以及可信设备授权、模拟信令后的双方历史。测试使用回环地址与临时数据库，不打开摄像头或麦克风。

[桌面会话](../tools/check_desktop.py)、[密码重设](../tools/check_reset.py)与[机器人](../tools/check_bot.py)也可单独运行，均接受 `--mysql-bin <MySQL-8.4-bin> --binaries target/release`。前两项分别验证五个原生平台的会话隔离与包含 Web 的六个会话统一撤销，机器人套件仅使用本机模拟模型。

浏览器测试独立运行。先构建 [Web 客户端](../Client_Web/)、Windows CLI、Rust 服务端和 `rlc`，准备本机 Chrome 与 Python Playwright。以下脚本也接受上述两个参数，使用临时 HTTPS 证书、回环代理和独立 MySQL。

| 脚本 | 检查范围 |
| --- | --- |
| [interop.py](../Client_Web/tests/interop.py) | 浏览器与 Windows CLI 的双向加密文字、刷新恢复与独立退出 |
| [browser.py](../Client_Web/tests/browser.py) | 输入与录制提示、群聊文字、模拟 Bot 和思考状态 |
| [recovery.py](../Client_Web/tests/recovery.py) | 空闲续期、断线恢复、同平台替换、六端并存、标签页互斥和跨源拒绝 |

单独使用下表中的邮箱和群聊脚本时，每个套件需要单独的本机空库。通过环境提供 `RIPPLE_MYSQL_URL`，目标必须为 `127.0.0.1`、显式端口及以 `_test` 结尾的数据库名。准备 Python 3、`rlc.exe` 和 Windows Release 程序，伪终端用例还需 pywinpty 与 pyte。[本机 TLS 测试工具](../tools/check_mysql.py) 使用宿主 `openssl.exe` 生成临时证书，可复用 Git for Windows 自带的命令。该工具仅供联调，Android 的 Rust 核心使用 rustls 和 ring。套件独立启动回环服务，使用临时密钥和模拟邮件，不需要生产凭据。

| 命令 | 检查范围 |
| --- | --- |
| `python -B Protocol/tests/check_protocol.py` | 协议字段及请求响应配对 |
| `python -B tools/check_email.py --replacement` | 注册、登录、会话替换及恢复 |
| `python -B tools/check_email.py --social-only` | 公开资料、头像引用、好友、媒体、历史和已读 |
| `python -B tools/check_updates.py` | 账号分页、设备独立游标、回执、删除、通话、Bot 和重启补拉 |
| `python -B tools/check_groups.py` | 群通知、重启、成员期与分页 |
| `python -B Client_CLI/tests/check_terminal.py` | Windows 伪终端登录、未读、聊天、资料和退出 |

## WebSocket 握手约定

浏览器从 HTTPS 站点的 `/ripple/web/` 加载静态文件，使用同一主机与端口连接 `wss://<站点主机>/ripple/web/rpc`。HTTP Upgrade 成功返回 `101 Switching Protocols` 后，浏览器仍需发送 RL 第 1 层 Hello 并完成会话认证。登录、消息、通知和回执都走二进制 RPC。

1. 启动 Rust 服务前设置 `RIPPLE_WEB_ORIGIN`，例如 `https://chat.example.test`。只填写源，非默认端口须保留，不加路径或末尾斜杠。未设置时仅接受原生传输。
2. 在同机反向代理上为 `/ripple/web/rpc` 保留 HTTP/1.1 升级。官网方案由 Nginx 经 TLS 转发到 `127.0.0.1:7444`，校验上游证书，保留路径及站点的 `Host`、`Origin` 和子协议 `ripple.rl`。用真实客户端地址覆盖 `X-Real-IP`，用于登录限流。Rust 只允许回环连接升级。原生客户端继续直连 7444。
3. [服务端](../Server/src/network/websocket.rs)要求 WSS 的 Hello 声明平台 6。每条二进制消息恰好包含一个 [RL Frame](Protocol.md#浏览器连接)，总长至多 1 MiB。WebSocket 已提供消息边界，四字节大端长度头仅用于原生 TCP 连接。

本机开发可用 [gateway.mjs](../Client_Web/gateway.mjs) 在回环地址提供 HTTPS 页面和升级转发。它使用单独的开发证书，不解析 RL 业务内容。官网方案由 Nginx 承担这一职责。
