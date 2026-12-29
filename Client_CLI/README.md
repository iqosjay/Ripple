# Ripple CLI · Windows 与 Linux

## 通信与登录位置

真人私聊文字、图片、音频、视频和本人草稿使用[端到端加密](../Docs/PrivateChats.md)。恢复原会话可继续读取，退出后重新登录只能解密后续消息。群聊和机器人由服务器处理。终端没有通话入口，可以在聊天里查看[通话图标、时长或未接通状态](../Docs/Calls.md#通话记录)。

独立邮箱程序和 `ripple-cli` 的 `probe`、`login` 都使用 [Client_Core](../Client_Core/README.md) 的异步接口。终端独立管理按键、文件选择、草稿交互和本机加密凭据。Windows 使用 `WindowsCli`，Linux 使用 `LinuxCli`。两端分别保持登录，可同时使用 Android 和 Windows 桌面。Linux 安装、会话安全与终端操作详见 [Linux CLI](../Client_Linux/README.md)。

## 邮箱账号

Windows 本地凭据和待确认的资料修改由 DPAPI 共同保护，位于当前 Windows 用户的 `Ripple/CLI/layer1` 目录。服务地址与 CA 隔离凭据。网络中断后，下次使用同一身份恢复时重试原补丁和操作 ID。退出登录时移除待发补丁。

Windows 发布给用户时使用独立邮箱版。先执行 `cargo build --release --locked -p ripple-cli --bin ripple-email`，再执行 `python -B tools/package_email.py`。`dist/Ripple-Email-Windows-x64.zip` 仅含 `Ripple.exe`、[简明说明](Release.txt) 和许可证。解压双击启动，地址和公开 CA 内置。账号会话仅保存在当前 Windows 用户配置中。

在 Windows Terminal 运行 `launch_client_email.cmd`。首次使用按 R 注册，输入自己的邮箱、两次相同密码和收到的注册验证码。密码为 15 至 128 个字符，不能全为空白或包含控制字符。注册后回到登录界面，核对邮箱，按 Enter 登录。已有账号直接按 Enter 输入邮箱和密码。

Windows 和 Linux 终端在登录、注册和重设密码时使用星号反馈，退格同步擦除。验证码和管道输入无反馈。

在登录菜单按 F 选择「Reset password」。输入注册邮箱和两次相同的新密码，再填写重设邮件中的六位验证码。注册验证码不能用于重设密码。成功后所有设备的旧会话失效，CLI 保留邮箱并等待重新输入新密码登录。新密码或验证码留空按 Enter 可返回登录菜单。

登录后进入使用的全屏终端。顶部显示本人昵称、用户 ID 和收到的申请数。

| 操作 | 按键 |
| --- | --- |
| 群聊列表、联系人、我的资料 | F2、F3、F4，或 G、C、P。Tab 轮换。 |
| 选择与查看 | ↑ ↓ 选择，I 查看群聊详情，Esc 返回。 |
| 发送文字 | F3 选已通过的好友，或 F2 选已加入的群聊，Enter 打开。Enter 发送，Ctrl+J 换行，Esc 返回。 |
| 文字草稿 | 暂停输入后自动同步。Ctrl+U 清空草稿。列表中带有「草稿」标记的聊天可继续编辑。 |
| 私聊动态 | 聊天标题下方显示对方正在输入、录音、录像或 Bot 正在思考。终端只在编辑真人私聊内容时发送输入状态。 |
| 私聊发送附件 | Ctrl+O 选图片、音频、MP4 视频。Windows 用文件选择器，Linux 在独立输入框中输入路径并回车发送，单个文件上限 16 MiB。 |
| 预览附件 | F6 选最近附件，↑↓ 切换，Enter 请求打开，Windows 使用系统弹窗，Linux 按 Y 确认后使用 xdg-open。Linux 还可按 S 另存。下载后校验文件，Esc 返回。 |
| 查找与添加联系人 | 输入 `/find 用户ID` 或 `/find 完整邮箱` 查看 ID、昵称、个签和已填写的性别。按 A，填对方的 ID 或邮箱，按 Enter 核对，再按 Enter 发送。 |
| 公开性别 | `/gender 内容` 设置，`/clear-gender` 清除。最多 32 个 Unicode 标量值，随个人资料公开。 |
| 公开个签 | `/bio 内容` 设置，`/clear-bio` 清除。最多 140 个字符，所有登录用户都可见。 |
| 同意或拒绝 | F3 选中「收到申请」，按 Y 同意或 N 拒绝，Enter 确认。Esc 可取消。 |
| 帮助与刷新 | F1 查看帮助，F5 刷新当前栏目。浏览时定时刷新联系人。 |
| 关闭或退出登录 | F10 或 Q 关闭并保留会话，L 退出登录。Enter 确认。 |

联系人列表优先显示自己在 Android 或桌面端设置的备注，同时展示对方的个签。

群聊按终端中可见的消息 ID 上报已读。自己发送的群消息显示「已读」，表示已有成员阅读。群资料编辑和入群审批请使用 Android 或 Windows 桌面端。

私聊和群聊的文字草稿在同一账号的设备间同步。停止输入 1.1 秒、终端失焦、离开聊天或正常退出时会提交变更。清空和发送成功后立即同步清除。未同步的编辑只保存在当前进程中，强制结束或连接中断可能丢失。请留意输入框下的同步状态。每份草稿最多 16384 个 UTF-8 字节，每条消息最多 4096 个字节。手机上的待发附件只保存在手机本地。

命令输入按 `/`。`/contacts`、`/add 用户ID`、`/accept 用户ID`、`/decline 用户ID`、`/groups`、`/profile`、`/quit` 和 `/logout` 也可用于重定向输入。行模式每行执行一条指令，直接提交，处理申请时根据对方的用户 ID 匹配收到的申请。

行模式下用 `/chat 用户ID` 或 `/group 群号` 进入聊天。`/draft` 查看草稿，`/draft 文字` 设置并同步单行草稿，`/clear-draft` 清空，`/send` 发送当前草稿，`/send 文字` 直接发送指定内容。`/history` 查看历史，`/back` 返回。私聊还支持 `/file 文件路径` 和 `/save 消息编号 新文件路径`，另存文件不会覆盖原文件。

下次启动会自动尝试恢复。Windows 使用当前用户的 DPAPI 在 `%LOCALAPPDATA%\Ripple\CLI` 保护设备和会话数据，按服务器与 CA 隔离。密码只在登录过程中使用，不写入文件。

## 本地运行与验证

在工程根目录使用 `launch_client_email.cmd` 启动已构建的正式客户端。测试自建服务可用 `target/release/ripple-cli.exe login --server 127.0.0.1:7444 --ca path/to/ca.pem`。请使用与证书匹配的实际地址。

[账号与社交回归](../tools/check_email.py)使用隔离的 MySQL 库、本地证书和邮件桩。`--social-only` 覆盖真实 CLI 子进程的注册后登录、申请、同意、文本和媒体收发。[重设密码回归](../tools/check_reset.py)覆盖两次密码输入不一致、错误验证码、重设后重新登录及旧会话失效。参见[联调说明](../Docs/Connection.md)。
