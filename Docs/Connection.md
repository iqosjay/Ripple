# v1 构建与连接联调

邮箱注册与登录使用独立的 [Windows CLI 入口](../launch_client_email.cmd) 和 Android 登录页的「使用邮箱登录」。验证码只用于注册。两端的会话可分别恢复，见[邮箱联调](Email.md)。下列双账号流程用于演示服务。

Android 和 CLI 都可单独验证 TLS、Hello 和 Ping。连接[共享主机](HostedDemo.md)时使用随客户端提供的公开 CA，申请后输入固定演示码。本机开服需要 Git for Windows 或 PATH 中的 OpenSSL 3，验证码显示在本机服务端控制台。默认使用内存，无需邮件服务或数据库。启用持久化请先按 [MySQL 初始化与启动](Database.md#初始化与启动)准备环境。

## 手机和 Windows 互发消息

默认地址指向[共享主机演示服务](HostedDemo.md)。使用该环境可以跳过本机服务器和导入证书步骤。以下为切换到 Windows 局域网服务的流程。

1. 手机和电脑接入同一局域网。在电脑运行 `launch_server.cmd`，保留服务端窗口。确认显示的 IPv4 是手机能访问的局域网地址。若显示 `127.0.0.1`，按下文的多网卡说明指定地址后重新启动。
2. 首次打开涟音，在登录页版本号上 1.2 秒内连点 5 次，输入[六位调试密码](Android.md#调试入口与会话边界)进入调试页，填写窗口显示的 IPv4 和端口。只将窗口提示的公开 `ca.pem` 传到手机，点「选择 CA 证书」，核对 SHA-256 指纹后点「测试连接」。测试成功后点击「保存」，再返回登录页。
3. 在登录页切换至演示账号，选择 Alice，点「获取验证码」，在 75 秒内输入服务端窗口为 Alice 显示的 6 位验证码，点「登录」。在会话列表点 Bob 进入聊天。
4. 在电脑从同一目录启动 `launch_client_local.cmd`，选择 Bob，输入 Bob 的验证码。先停留在「最近会话」，让 Android 发送一条消息并检查电脑上的未读计数。电脑按 Enter 进入聊天，消息稳定显示后，手机发出的消息应从单勾变为双勾。
5. Android 可用回车插入换行，点发送按钮提交。CLI 在聊天页按 Ctrl+J 换行，按 Enter 发送。两端均使用 Unicode 文本，每条最多 4096 个 UTF-8 字节。手机长按消息选择「删除」时，默认删除本人服务器副本。撤回本人发出的消息时，勾选「同时为对方删除」。电脑端按下方[快捷键和命令](#终端快捷键和命令)操作。

Android 导入时会保存公开 CA，「测试连接」不保存设置，未登录时点击「保存」写入地址、端口并保留设备 UUID。无需安装系统证书。再次连接同一服务端可直接登录。源码根目录和解压目录的脚本分别生成 CA，切换时请在登录页通过版本号进入调试页，选用当前服务端的证书并重新测试。已登录时可在侧栏底部版本号上执行同样的手势，临时编辑 IP 和端口，使用当前 CA 测试连接。结果不会改变登录会话或保存的设置。点击「保存」后，已登录时的新地址将在退出登录后生效。点「稍后」保留当前连接，点「退出」清除当前登录会话并启用新地址。更换 CA 前需退出登录。

Android 各页面共用一条顶部栏。在「会话」页点左上角三横线按钮打开侧栏，选择「应用主题」进入 [主题页](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/ThemeActivity.kt)，也可进入「系统设置」或「开源许可」。点击「退出登录」并确认后才注销本机账号。右上角的搜索按钮按对方名称或 ID 筛选会话。应用重开时先显示会话列表，后台静默恢复。暂时断网会保留会话。默认演示模式下服务端重启会使凭证失效。启用 [Android 会话持久化](Email.md) 后可跨服务重启恢复。

### 图片、语音和圆形视频联调

1. 启动本次更新的服务端和 CLI，Android 使用对应版本的 APK。旧版附件客户端不识别圆形视频。默认内存模式重启后需重新登录，消息和附件会清空。会话持久化及独立的邮箱入口参见 [邮箱登录](Email.md)。
2. 点聊天输入框左侧的笑脸插入表情，长按带标记的表情选肤色。点回形针选图片，预览后点发送。
3. 清空输入框，轻点右侧按钮切换语音和视频。首次授权后重新按住，录制至少半秒，在线时松手发送。左滑取消，上滑锁定后可以停止并预览。文件上限 16 MiB，语音最长 5 分钟，视频最长 60 秒。
4. Windows CLI 显示消息号及类型。输入 `/save 2 photo.jpg`、`/save 3 recording.m4a` 或 `/save 4 round.mp4`，按实际消息号和文件类型替换。路径可以包含空格，不能覆盖已有文件。要从电脑发送附件，在聊天页按 Ctrl+O，填入文件路径后按 Enter，再检查并确认。圆形是客户端显示效果，保存的 MP4 可能包含圆外画面。
5. 使用另一台 Android 登录对方账号时可点开照片、播放语音和圆形视频。断线后上传任务在当前应用进程内重试。进程内限额、传输校验与本机回环脚本见 [服务端说明](../Server/README.md)。

### 实时消息和兼容性

- 协议仍为 v1。新版 Android 和 Windows CLI 都发送 `client_version = "0.1.1"`，并在 Hello 中声明 `supports_message_events = true`。新版演示服务在登录前拒绝缺少该能力的旧客户端，返回 `UNSUPPORTED_VERSION`。相同版本字符串不能代替能力标记。旧 ZIP 里的 CLI 需要更新。
- 服务端在 Hello 中分别返回 `supports_message_events` 和 `supports_profiles`。缺少前者时不能使用服务器删除、撤回和已读，缺少后者时不能使用演示资料编辑。新版演示服务对已声明账号事件且版本为 `0.1.1` 或 `0.1.2` 的已鉴权连接启用推送，其他声明该能力的版本可补拉。未启用 `--demo` 或 `--email` 时仅支持 Hello 和 Ping。
- 登录或恢复后先用 `GetUpdates` 补齐历史。账号同步序号覆盖消息、回执和删除，不能当作消息号或未读数。推送和补拉按连续序号去重，发现缺口立即补拉。Android 返回前台时补拉。CLI 每 20 秒核对增量并刷新资料，平时持续接收推送。网络断开后 CLI 需重新启动并登录，登录时从头重放仍然可见的历史。

## 在 Windows 上运行 Alice 与 Bob

直连腾讯云使用 [launch_client_remote.cmd](../launch_client_remote.cmd)，无需运行本机服务器。按[远程登录步骤](HostedDemo.md)申请后输入固定演示码。只检查连接可执行 `.\launch_client_remote.cmd probe`。远程入口固定使用部署地址和配套公开 CA，忽略 `RIPPLE_IP`、`RIPPLE_PORT` 和 `RIPPLE_CA`。

以下步骤使用 [launch_client_local.cmd](../launch_client_local.cmd)。本地服务启动后可以先运行 `.\launch_client_local.cmd probe`。两种探测均只进行 TLS、Hello、Ping，不申请验证码。新版演示服务应显示 `Message events true | Profiles true`。

如已有[最新 Windows 压缩包](Handoff.md)，完整解压并保留 `tools` 子目录，直接运行脚本。使用源码时，安装 Rust 的 MSVC 工具链、Visual Studio C++ 生成工具、Windows SDK、CMake 和 protoc，在工程根目录执行 `cargo build --release --locked`，两个程序会生成在 `target/release/`。默认工具链为 GNU 时，可用 `cargo +stable-x86_64-pc-windows-msvc build --release --locked` 指定已安装的 MSVC 工具链。Android 使用独立的 protoc，详见 [Android Release](Android.md)。

1. 双击 `launch_server.cmd`，保留服务端控制台。脚本优先选择带网关的私有局域网 IPv4，未找到时使用 127.0.0.1。端口默认为 7443。
2. 双击两次 `launch_client_local.cmd`，分别选 1 和 2。也可在两个终端分别执行 `.\launch_client_local.cmd Alice` 与 `.\launch_client_local.cmd Bob`。Alice 为 1001（alice@example.test），Bob 为 1002（bob@example.test）。
3. 将服务端窗口显示的演示验证码输入客户端，输入时不回显。新版演示服务的 Alice 和 Bob 共用固定测试码，每次登录仍须单独申请。75 秒内最多尝试 3 次。若过期，重新启动对应的客户端。演示不发送真实邮件。
4. 在「最近会话」按 Enter 打开聊天，输入文字并按 Enter 发送。按 F10 并确认退出客户端，用 Ctrl+C 停止服务端。默认内存模式重启后清空演示数据。启用 MySQL 时，保持数据库和附件目录不变，重新登录后检查可见消息、回执和头像，以及已删除消息是否仍然隐藏。

多网卡时，在启动各窗口前设置同一组 `$env:RIPPLE_IP` 和 `$env:RIPPLE_PORT`。服务端启动时在脚本所在目录的 `.local/demo-tls/` 生成本机 CA 和服务器证书，地址变化时重新签发服务器证书。只把 `ca.pem` 传到另一台电脑或手机，核对控制台打印的 SHA-256 指纹。异机 CLI 还要把 `$env:RIPPLE_CA` 指向收到的公开 CA 文件。所有 `.key` 文件仅保留在服务器本机。

### 终端快捷键和命令

标准输入输出都连接终端时，[邮箱账号](../Client_Windows/README.md#邮箱账号)和演示账号登录后复用[全屏终端](../Client_Windows/src/console.rs)。邮箱版按 F3 查看联系人，A 添加，↑ ↓ 选择收到的申请，Y 同意或 N 拒绝，再按 Enter 确认。F2 和 F4 分别查看群聊与个人资料。

下表适用于[演示账号](../Client_Windows/src/demo/terminal.rs)。建议使用支持 UTF-8 的终端，窗口至少 42 列、16 行。弹窗中 Enter 确认，Esc 取消。字母快捷键使用小写。

| 场景 | 操作 |
| --- | --- |
| 导航 | F1 帮助，F2 最近会话，F3 联系人，F4 我的资料，F5 刷新资料和消息，F10 退出。非输入状态下可用 Tab 切换主界面。 |
| 最近会话、联系人 | 会话列表按 Enter 打开聊天。联系人列表按 Enter 查看对方资料，再按 Enter 发消息。Esc 返回。 |
| 聊天 | Enter 发送，Ctrl+J 换行，Ctrl+O 输入附件路径，Ctrl+P 打开对方资料。要发送以斜杠开头的文字，输入 `//` 再接正文。 |
| 浏览消息 | ↑ 从最新一条开始选中，↑ / ↓ 切换消息，PgUp / PgDn 浏览长消息，Esc 回到输入。选中后 Delete 仅为我删除，`u` 为双方撤回自己发出的消息，`s` 另存附件。 |
| 我的资料 | `n` 修改昵称，`a` 选择本地头像并预览，Delete 移除头像，`s` 另存头像。查看对方资料时也可按 `s` 另存对方头像。 |

聊天页可直接输入[斜杠命令](../Client_Windows/src/demo/actions.rs)，其他主界面按 `/` 进入命令输入。示例中的消息号、路径和昵称换成实际值。

| 命令 | 作用 |
| --- | --- |
| `/help`、`/chats`、`/contacts`、`/profile` | 帮助、最近会话、联系人、我的资料。行模式下后三者输出双方昵称、ID 和未读数。 |
| `/read 12` | 将对方发来的第 12 号消息标为已读，不会连带标记更早的消息。 |
| `/delete 12`、`/unsend 12` | 前者删除自己的服务器副本并同步至自己其他设备，后者仅作者可用，撤回双方消息。 |
| `/send "D:\Pictures\test photo.png"`、`/save 12 photo.jpg` | 发送本地附件，或保存指定消息中的附件。目标必须是新文件。 |
| `/nick 山间`、`/avatar portrait.png`、`/avatar -` | 修改本人昵称、上传头像、清除头像。登录账号名称仍为 Alice 或 Bob。 |
| `/photo me mine.jpg`、`/photo peer peer.jpg` | 另存本人或对方当前头像，不覆盖已有文件。 |
| `/quit` | 退出登录并关闭客户端。 |

只有聊天页中当前可见的对方消息才会自动上报已读。交互终端收到失焦事件、打开弹窗或进入命令表单时暂停判定，消息稳定显示 250 毫秒后上报。终端若未向应用转发焦点变化，客户端无法可靠判断窗口是否被遮挡。任一标准流重定向时使用行模式，不自动标为已读。此时可显式使用 `/read`，各项命令直接执行，无交互确认或头像预览。

上传源文件必须为非空本地文件，最大 16 MiB。JPEG、PNG 和 WebP 会转成 JPEG，聊天图片最长边为 4096 像素，头像居中裁切至不超过 512 像素的正方形。音频支持 MP3、M4A、WAV、OGG、Opus、FLAC，需可读取有效时长。MP4 作为圆形视频发送，CLI 不转码或裁掉圆外画面。接收附件时按消息号另存，使用前请确认来源。

### 本机回归

以下脚本使用已生成的可执行文件和测试数据，覆盖不同的交互路径。运行本机内存演示前先确保未指向持久化环境。数据库测试分别使用独立的回环空库并通过环境注入连接信息。

| 命令 | 检查范围 |
| --- | --- |
| `python -B tools/check_demo.py` | 本机启动脚本、探测、验证码错误后重试、双向 Unicode 收发和退出。 |
| `python -B Client_Windows/tests/check_terminal.py` | 需 pywinpty 和 pyte。用伪终端检查导航、未读、逐条回执、撤回、本人删除、昵称和头像、图片收发及退出。 |
| `python -B Client_Windows/tests/check_media.py --transport-only` | 用合成字节验证分块传输、恢复和保存，不测试媒体播放。 |
| `python -B tools/check_mysql.py --sessions --bulk` | 按[私聊回归前提](Database.md#本机回归测试)准备迁移。检查会话恢复、并发、重启、事件重放、删除、回执、头像与附件权限。 |
| `python -B tools/check_email.py --replacement` | 按[邮箱模式](Email.md)另备空库和 0001、0002、0003、0004、0006、0007、0008、0009、0010。模拟发信，验证注册、密码登录、持久会话与同平台替换，不调用实际邮件投递。 |

2026-12-24 上述五组本机回归通过。共享主机更新后，远程探测返回两项能力均为真。探测不验证账号登录和跨端实聊。

## 工程构成

| 组件 | 入口 | 作用 |
| --- | --- | --- |
| Rust 共享库 | [ripple-wire](../Protocol/rust/src/lib.rs) | [Protobuf 绑定入口](../Protocol/rust/build.rs)、[帧编解码](../Protocol/rust/src/codec.rs)、[异步读写](../Protocol/rust/src/frame.rs)、RPC 类型检查、TLS 配置 |
| Rust 服务端 | [ripple-server](../Server/README.md) | Tokio 连接管理、RPC 网关、会话、路由、推送及可选演示服务 |
| Windows CLI | [ripple-cli](../Client_Windows/src/main.rs) | `probe` 检查连接与能力，`demo` 登录并收发消息、管理资料与附件，`login` 使用独立邮箱服务注册、登录、恢复会话、管理联系人申请并查看资料和群列表 |
| Android | [LauncherActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/LauncherActivity.kt) | 演示登录、会话列表、共用资料页、文字、表情、图片、语音和圆形视频私聊、服务器设置、语言和帮助。工作线程经 JNI 调用 C++ 传输层 |

### 构建前提

- Rust 工作区在工程根目录。使用 Cargo.lock 锁定依赖。prost-build 在构建时通过环境变量 `PROTOC` 或 PATH 查找支持 proto3 optional 的 protoc。生成文件留在 Cargo 的 OUT_DIR。TLS 使用 rustls 的 AWS-LC 提供程序，构建环境还需要配套的原生工具链。
- Android 工程根目录为 `Client_Android`。使用 Gradle 9.5.0、Android Gradle Plugin 9.3.3、SDK 37、NDK 28.2.13676358 和 CMake 3.22.1。原生依赖准备方法见 [lib_core 说明](../Client_Android/lib_core/README.md)。主机生成 C++ 绑定的 protoc 必须匹配目标 Protobuf 运行库，不能直接假定与 Rust 构建时的工具相同。
- 以下手动联调命令只调用已有程序。已用脚本启动服务端时，可直接使用它打印的地址与公开 CA，从第 2 步开始。

## 局域网验证

示例中服务器地址为 `192.168.1.10:7443`。改成实际主机 IPv4，确保证书的 IP SAN 包含该地址。使用同一套 CA 签发的服务器证书，私钥和所有凭证均放在工程外。客户端只导入公开 CA 证书。不要把服务器私钥、根 CA 私钥或带私钥的证书包传给客户端。

1. 在已放置服务端可执行文件的终端中启动监听。服务器证书链以叶证书开头，按顺序附上中间证书。
   ```powershell
   .\ripple-server.exe --bind 192.168.1.10:7443 --cert .\server.pem --key .\server.key
   ```
2. 在第二个终端中运行连接检查。使用单张 PEM 格式的公开 CA 证书，文件不能超过 64 KiB。
   ```powershell
   .\ripple-cli.exe probe --server 192.168.1.10:7443 --ca .\ca.pem
   ```
3. Android 设备与电脑处在相同网段。在登录页版本号上 1.2 秒内连点 5 次，通过调试密码验证后在调试页填写同一个 IP 和端口，选择 CA，核对指纹后点击「测试连接」，测试通过后点「保存」。系统请求局域网权限时予以允许。不依赖 USB 端口转发。
4. 预期两端都得到成功应答。CLI 应显示版本 1、最大帧长 1048576、心跳 30000 毫秒及本次 Ping 的实际耗时。此时未完成用户登录。

## 检查点

- [TLS 配置](../Protocol/rust/src/tls.rs) 限制为 TLS 1.3 和 TLS_AES_256_GCM_SHA384。错选 CA、证书无效或 IP 不匹配时，必须在 Hello 前失败，不允许跳过校验。
- 两端以请求号 1 发送 Hello。设备 ID 为 16 字节 UUIDv4，平台分别为 ANDROID 和 WINDOWS_CLI。CLI 的临时设备 ID 仅用于本次探测。
- 服务端确认支持 v1 后，客户端以请求号 2 发 Ping。只有收到对应的有效 Pong 才显示连接成功。仅 TCP 建连或 TLS 握手完成都不代表探测通过。
- [协议样例](Protocol.md) 中请求号 1 的 Ping 用于独立验证编码。它不能直接充当新连接的首帧。
- Hello 只协商协议，不授予账号权限。未实现的 RPC 返回 UNSUPPORTED_METHOD。不能将该错误作为静默登录失败或强制退出依据。
- 连接探测是一次性操作。[邮箱入口](Email.md)提供独立身份验证、资料查询、联系人申请与[群聊](Groups.md)。按 F3 选已通过的好友，按 Enter 打开私聊。具体进度见 [开发交接](Handoff.md)。
