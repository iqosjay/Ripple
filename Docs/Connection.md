# 连接与联调

Android 与 Windows CLI 通过 TCP、TLS 1.3 和 Protobuf RPC 连接同一个服务。[正式部署](Deployment.md)使用 7444。自研 RPC 不经过 HTTP。服务端调用云邮件服务的流程见[邮箱](Email.md)。

## 使用内置服务

Android 默认使用内置地址和公开 CA。Windows 可使用已解压的 `Ripple.exe`，或在源码构建后运行 [launch_client_email.cmd](../launch_client_email.cmd)。按 R 注册，注册后凭邮箱和密码登录。两位用户按 ID 互加好友，对方通过后即可私聊。Windows 终端按 F3 选联系人，Enter 聊天。Android 点侧栏头像改昵称或设置照片。

## 自建服务

1. 在工程根目录设置可用的 `protoc`。构建命令为 `cargo build --release --locked --workspace`。服务端、CLI 和协议检查入口见[服务说明](../Server/README.md)。
2. 准备 [MySQL 8.4 数据库](Database.md#初始化与启动)、[认证与邮件环境](Email.md#服务端)、匹配服务地址 IP SAN 的证书和私钥。Windows 的 [launch_server.cmd](../launch_server.cmd) 从 `RIPPLE_TLS_CERT` 和 `RIPPLE_TLS_KEY` 读取证书及私钥路径，默认 `RIPPLE_BIND=127.0.0.1:7444`。测试手机连接时改为电脑的局域网地址并按需放行端口。
3. 从 Windows 使用下列命令验证。将回环地址和公开 CA 路径换成自己的值。`probe` 仅检查连接、证书和协议协商。

```powershell
.\target\release\ripple-cli.exe probe --server 127.0.0.1:7444 --ca .\ca.pem
.\target\release\ripple-cli.exe login --server 127.0.0.1:7444 --ca .\ca.pem
```

4. Android 在[调试页](Android.md#调试入口与会话边界)填写电脑的 IPv4 和端口，导入公开 CA，在同一局域网测试。不要将服务器私钥交给客户端。连接失败按监听地址、主机防火墙、端口、证书信任、IP SAN 和系统时间依次排查。登录失败另查服务启动模式和会话状态。

## 隔离验证

每个集成套件使用单独的已迁移本机空库。通过环境提供 `RIPPLE_MYSQL_URL`，目标必须为 `127.0.0.1`、显式端口及以 `_test` 结尾的数据库名。准备 Python、protobuf、protoc、OpenSSL 和 Windows Release 程序，伪终端用例还需 pywinpty 与 pyte。套件独立启动回环服务，使用临时密钥和模拟邮件，不需要生产凭据。

| 命令 | 检查范围 |
| --- | --- |
| `python -B Protocol/tests/check_protocol.py` | 协议字段及请求响应配对 |
| `python -B tools/check_email.py --replacement` | 注册、登录、会话替换及恢复 |
| `python -B tools/check_email.py --social-only` | 公开资料、头像引用、好友、媒体、历史和已读 |
| `python -B tools/check_groups.py` | 群通知、重启、成员期与分页 |
| `python -B Client_Windows/tests/check_terminal.py` | Windows 伪终端登录、未读、聊天、资料和退出 |
