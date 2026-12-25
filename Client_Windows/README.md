# Ripple Windows CLI

## 邮箱账号

发布给用户时使用独立邮箱版。先执行 `cargo build --release --locked -p ripple-cli --bin ripple-email`，再执行 `python -B tools/package_email.py`。`dist/Ripple-Email-Windows-x64.zip` 仅含 `Ripple.exe`、[简明说明](Release.txt) 和许可证。解压双击启动，地址和公开 CA 内置。账号会话仅保存在当前 Windows 用户配置中。

在 Windows Terminal 运行 `launch_client_email.cmd`，也可以在 `launch_client_remote.cmd` 选择 3。首次使用按 R 注册，输入自己的邮箱、两次相同密码和收到的注册验证码。密码为 15 至 128 个字符，不能全为空白或包含控制字符。注册后回到登录界面，核对邮箱，按 Enter 登录。已有账号直接按 Enter 输入邮箱和密码。

登录后进入与演示版共用的全屏终端。顶部显示本人昵称、用户 ID 和收到的申请数。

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

## 演示私聊

在 Windows Terminal 中运行。远程演示使用 `launch_client_remote.cmd`，选择 Alice 或 Bob。申请成功后直接输入固定演示码。测试公网连接可以运行 `launch_client_remote.cmd probe`，不需要登录。

本地演示需要 OpenSSL 3 或 Git for Windows。解压到可写目录，打开 `launch_server.cmd`，再分别打开两个 `launch_client_local.cmd`。从本地服务窗口获取各自的登录验证码。默认内存服务关闭后不保留消息。两个入口的登录身份固定，修改昵称不会改变账号。不要发送私人内容。

| 操作 | 按键 |
| --- | --- |
| 会话、联系人、本人资料 | F2、F3、F4 或 Tab |
| 打开选中项、发送文字 | Enter |
| 返回、取消操作 | Esc |
| 帮助、刷新、退出 | F1、F5、F10 |
| 聊天时换行、选附件、查看对方资料 | Ctrl+J、Ctrl+O、Ctrl+P |
| 选择消息、查看长消息 | ↑ ↓、PgUp PgDn |
| 仅为自己删除、为双方撤回自己的消息、保存附件 | 选中消息后按 Del、U、S |
| 更改昵称、上传头像、移除头像 | 在本人资料按 N、A、Del |
| 保存本人或对方的头像 | 在相应资料页按 S |

在聊天页直接输入命令。路径可以带空格，保存时请选择新文件名。图片输入支持 JPEG、PNG、WebP，发送时转换为 JPEG。音频支持 WAV、M4A、MP3、FLAC、OGG 和 Opus。MP4 按圆形视频发送，原始画面不会被裁去，保存后仍可看到圆外内容。源文件限 16 MiB。

```text
/send D:\Pictures\photo.jpg
/save 12 D:\Downloads\received.jpg
/nick 青山
/avatar D:\Pictures\portrait.png
/avatar -
/photo peer D:\Downloads\avatar.jpg
```

交互窗口只上报处于焦点且在聊天区可见的消息。标准输入或输出重定向时自动使用逐行模式，输入 `/read 12` 明确报告已读，`/delete 12` 删除本账号副本，`/unsend 12` 撤回自己发出的消息，`/quit` 退出。逐行模式的命令立即执行，不弹出确认。双斜线可发送以斜线开头的文字。
