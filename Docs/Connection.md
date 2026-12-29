# 连接与联调

Android、两个桌面端与两种 CLI 使用[共享 Rust 核心](../Client_Core/)通过 TCP、TLS 1.3 和 RL RPC 连接服务端。CLI 直接使用异步接口，Android 和桌面端在工作线程调用阻塞接口。同一账号可按平台独立登录。未来 Web 客户端的[握手约定](#websocket-握手约定)仅适用于浏览器。服务端调用云邮件服务的流程见[邮箱](Email.md)。

[正式服务](Deployment.md)使用 7444，支持平台 1–5。[Linux CLI](../Client_Linux/README.md) 和 [Linux 桌面](../Client_Linux/desktop/)分别使用平台 4 和 5，可以同时登录。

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

[密文权限](../tools/check_e2ee.py)、[五端私聊](../tools/check_private.py)和[通话记录](../tools/check_calls.py)分别覆盖收件设备校验、十个会话之间的消息与附件收发、模拟信令后的双方历史。测试使用回环地址与临时数据库，不打开摄像头或麦克风。

[桌面会话](../tools/check_desktop.py)、[密码重设](../tools/check_reset.py)与[机器人](../tools/check_bot.py)也可单独运行，均接受 `--mysql-bin <MySQL-8.4-bin> --binaries target/release`。前两项验证五平台的会话隔离与统一撤销，机器人套件仅使用本机模拟模型。

单独使用下表中的邮箱和群聊脚本时，每个套件需要单独的本机空库。通过环境提供 `RIPPLE_MYSQL_URL`，目标必须为 `127.0.0.1`、显式端口及以 `_test` 结尾的数据库名。准备 Python 3、`rlc.exe` 和 Windows Release 程序，伪终端用例还需 pywinpty 与 pyte。[本机 TLS 测试工具](../tools/check_mysql.py) 使用宿主 `openssl.exe` 生成临时证书，可复用 Git for Windows 自带的命令。该工具仅供联调，Android 的 Rust 核心使用 rustls 和 ring。套件独立启动回环服务，使用临时密钥和模拟邮件，不需要生产凭据。

| 命令 | 检查范围 |
| --- | --- |
| `python -B Protocol/tests/check_protocol.py` | 协议字段及请求响应配对 |
| `python -B tools/check_email.py --replacement` | 注册、登录、会话替换及恢复 |
| `python -B tools/check_email.py --social-only` | 公开资料、头像引用、好友、媒体、历史和已读 |
| `python -B tools/check_groups.py` | 群通知、重启、成员期与分页 |
| `python -B Client_CLI/tests/check_terminal.py` | Windows 伪终端登录、未读、聊天、资料和退出 |

## WebSocket 握手约定

**2026-12-26 已确认。** 未来 `Client_Web` 可以使用 WebSocket 建连所需的 HTTP 握手。此例外仅限建连。握手成功后仍使用 Ripple 的 RL RPC 处理 Hello、会话鉴权、收发消息、推送、回执、同步和附件传输，不为这些业务另设 HTTP 接口。

普通网页无法像原生客户端一样直接打开任意 TCP 连接。Chrome 的 [Direct Sockets](https://developer.chrome.com/docs/iwa/direct-sockets) 需要隔离式 Web 应用环境。采用 [RFC 6455 第 1.3 节](https://www.rfc-editor.org/rfc/rfc6455#section-1.3) 描述的 HTTP/1.1 流程时，浏览器先建立 TLS 连接，再发出 HTTP Upgrade 请求。服务端返回 `101 Switching Protocols` 只表示协议切换成功，客户端仍需发送 Ripple Hello 并完成鉴权。

**后续接入建议，尚未实施。**

- 浏览器使用 `wss://`，建议由 Rust 服务端提供独立入口，端口可选 443。Android、两个桌面端和两种 CLI 继续使用现有 TCP + TLS 1.3 入口。当前 7444 不接受 WebSocket 握手。
- 每条 [WebSocket 二进制消息](https://developer.mozilla.org/en-US/docs/Web/API/WebSocket/send)承载一个完整的 [Ripple v1 数据帧](Protocol.md#数据帧)，保留 4 字节大端长度 N 和 N 字节 RL 正文。按[现有编解码器](../Protocol/rust/src/codec.rs)限制 N 为 1 至 1,048,576。接收时限制整条消息的大小，在 [WebSocket 分片](https://www.rfc-editor.org/rfc/rfc6455#section-5.4)重组后核对总长度等于 `4 + N`。
- 在 [Rust 传输层](../Server/src/network/transport.rs)适配消息边界，在[连接处理](../Server/src/network/connection.rs)中复用现有网关与会话逻辑。立项时需补充 [Platform](../Protocol/ripple/v1/common.rl) 的 Web 枚举和相应校验。当前仅预留 `Client_Web/`，没有新增监听端口或修改协议。
