# Ripple Windows CLI

## 邮箱账号

发布给用户时使用独立邮箱版。先执行 `cargo build --release --locked -p ripple-cli --bin ripple-email`，再执行 `python -B tools/package_email.py`。`dist/Ripple-Email-Windows-x64.zip` 仅含 `Ripple.exe`、[简明说明](Release.txt) 和许可证。解压双击启动，地址和公开 CA 内置。账号会话仅保存在当前 Windows 用户配置中。

在 Windows Terminal 运行 `launch_client_email.cmd`。首次使用按 R 注册，输入自己的邮箱、两次相同密码和收到的注册验证码。密码为 15 至 128 个字符，不能全为空白或包含控制字符。注册后回到登录界面，核对邮箱，按 Enter 登录。已有账号直接按 Enter 输入邮箱和密码。

登录后进入使用的全屏终端。顶部显示本人昵称、用户 ID 和收到的申请数。

| 操作 | 按键 |
| --- | --- |
| 群聊列表、联系人、我的资料 | F2、F3、F4，或 G、C、P。Tab 轮换。 |
| 选择与查看 | ↑ ↓ 选择，Enter 查看，Esc 返回。 |
| 与好友聊天 | F3 选已通过的好友，Enter 打开。Enter 发送，Ctrl+J 换行，Esc 返回。 |
| 发送附件 | Ctrl+O 选图片、音频、MP4 视频。选择完成后发送，单个文件上限 16 MiB。 |
| 预览附件 | F6 选最近附件，↑↓ 切换，Enter 弹出 Windows 原生提示。确认后下载、校验文件并交给默认查看器或播放器，Esc 回到输入。 |
| 添加联系人 | 按 A，填对方的用户 ID，按 Enter 核对，再按 Enter 发送。 |
| 同意或拒绝 | F3 选中「收到申请」，按 Y 同意或 N 拒绝，Enter 确认。Esc 可取消。 |
| 帮助与刷新 | F1 查看帮助，F5 刷新当前栏目。浏览时定时刷新联系人。 |
| 关闭或退出登录 | F10 或 Q 关闭并保留会话，L 退出登录。Enter 确认。 |

命令输入按 `/`。`/contacts`、`/add 用户ID`、`/accept 用户ID`、`/decline 用户ID`、`/groups`、`/profile`、`/quit` 和 `/logout` 也可用于重定向输入。行模式每行执行一条指令，直接提交，处理申请时根据对方的用户 ID 匹配收到的申请。行模式下使用 `/chat 用户ID`、`/send 文字`、`/file 文件路径`、`/history`、`/save 消息编号 新文件路径` 和 `/back`。另存文件不会覆盖原文件。

下次启动会自动尝试恢复。Windows 使用当前用户的 DPAPI 在 `%LOCALAPPDATA%\Ripple\CLI` 保护设备和会话数据，按服务器与 CA 隔离。密码只在登录过程中使用，不写入文件。

## 本地运行与验证

在工程根目录使用 `launch_client_email.cmd` 启动已构建的正式客户端。测试自建服务可用 `target/release/ripple-cli.exe login --server 127.0.0.1:7444 --ca path/to/ca.pem`。请使用与证书匹配的实际地址。

[账号与社交回归](../tools/check_email.py)使用隔离的 MySQL 库、本地证书和邮件桩。`--social-only` 覆盖真实 CLI 子进程的注册后登录、申请、同意、文本和媒体收发。参见[联调说明](../Docs/Connection.md)。
