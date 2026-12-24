# v1 构建与连接联调

Android 和 CLI 都可单独验证 TLS、Hello 和 Ping。双账号演示使用本机控制台验证码，默认使用内存，无需邮件服务或数据库。启用持久化请先按 [MySQL 初始化与启动](Database.md#初始化与启动) 准备环境。以下步骤使用同一套新版演示服务端和客户端。Windows 需要 Git for Windows 或 PATH 中的 OpenSSL 3，使用源码时先按下文生成 Release 程序。

## 手机和 Windows 互发消息

1. 手机和电脑接入同一局域网。在电脑运行 `launch_server.cmd`，保留服务端窗口。确认显示的 IPv4 是手机能访问的局域网地址。若显示 `127.0.0.1`，按下文的多网卡说明指定地址后重新启动。
2. 首次打开涟音，在登录页版本号上 1.2 秒内连点 5 次，输入[六位调试密码](Android.md#调试入口与会话边界)进入调试页，填写窗口显示的 IPv4 和端口。只将窗口提示的公开 `ca.pem` 传到手机，点「选择 CA 证书」，核对 SHA-256 指纹后点「测试连接」。测试成功后点击「保存」，再返回登录页。
3. 在登录页切换至演示账号，选择 Alice，点「获取验证码」，在 75 秒内输入服务端窗口为 Alice 显示的 6 位验证码，点「登录」。在会话列表点 Bob 进入聊天。
4. 在电脑从同一目录启动 `launch_client.cmd`，选择 Bob，输入 Bob 的验证码。Android 可用回车插入换行，点发送按钮提交。CLI 按回车发送一行，收到多行消息时逐行显示发送者。两端均使用 Unicode 文本，每条最多 4096 个 UTF-8 字节。旧版会拒绝含换行的消息，请配套更新服务端与客户端。

Android 导入时会保存公开 CA，「测试连接」不保存设置，未登录时点击「保存」写入地址、端口并保留设备 UUID。无需安装系统证书。再次连接同一服务端可直接登录。源码根目录和解压目录的脚本分别生成 CA，切换时请在登录页通过版本号进入调试页，选用当前服务端的证书并重新测试。已登录时可在侧栏底部版本号上执行同样的手势，临时编辑 IP 和端口，使用当前 CA 测试连接。结果不会改变登录会话或保存的设置。点击「保存」后，已登录时的新地址将在退出登录后生效。点「稍后」保留当前连接，点「退出」清除当前登录会话并启用新地址。更换 CA 前需退出登录。

Android 各页面共用一条顶部栏。在「会话」页点左上角三横线按钮打开侧栏，选择「应用主题」进入 [主题页](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/ThemeActivity.kt)，也可进入「系统设置」或「开源许可」。点击「退出登录」并确认后才注销本机账号。右上角的搜索按钮按对方名称或 ID 筛选会话。应用重开时先显示会话列表，后台静默恢复。暂时断网会保留会话。默认演示模式下服务端重启会使凭证失效。启用 [Android 会话持久化](Email.md) 后可跨服务重启恢复。

### 图片、语音和圆形视频联调

1. 启动本次更新的服务端和 CLI，Android 使用对应版本的 APK。旧版附件客户端不识别圆形视频。默认内存模式重启后需重新登录，消息和附件会清空。会话持久化及独立的邮箱入口参见 [邮箱登录](Email.md)。
2. 点聊天输入框左侧的笑脸插入表情，长按带标记的表情选肤色。点回形针选图片，预览后点发送。
3. 清空输入框，轻点右侧按钮切换语音和视频。首次授权后重新按住，录制至少半秒，在线时松手发送。左滑取消，上滑锁定后可以停止并预览。文件上限 16 MiB，语音最长 5 分钟，视频最长 60 秒。
4. Windows CLI 显示消息号及类型。输入 `/save 2 photo.jpg`、`/save 3 recording.m4a` 或 `/save 4 round.mp4`，按实际消息号和文件类型替换。路径可以包含空格，不能覆盖已有文件。CLI 只发送文字，附件由 Android 发送。圆形是客户端显示效果，保存的 MP4 可能包含圆外画面。
5. 使用另一台 Android 登录对方账号时可点开照片、播放语音和圆形视频。断线后上传任务在当前应用进程内重试。进程内限额、传输校验与本机回环脚本见 [服务端说明](../Server/README.md)。

### 实时消息和兼容性

- 当前 Android 与 Windows CLI 在 Hello 中发送 `client_version = "0.1.1"`。演示服务端只向声明这一版本且已鉴权的连接推送消息。这里的版本用于演示能力识别，协议仍为 v1，Windows 包名仍为 `Ripple-0.1.0-Windows-x64.zip`。
- 登录或恢复后先用 `GetUpdates` 补齐历史。新消息通过同一条 TLS 连接发给双方，包括发送端。客户端按连续同步序号去重，发现缺口立即补拉。Android 返回前台时补拉，空闲等待 20 秒后再次核对。CLI 每 20 秒核对一次，平时持续接收推送。
- 旧版 CLI 连接新版服务端仍按原有方式拉取消息。若新版客户端只能间歇收到消息，请先核实正在运行的服务端是否支持推送。最早只支持连接内登录的服务端无法签发 Android 演示凭证。未启用 `--demo` 或 `--email` 任一模式时，服务端只支持 Hello 和 Ping。

## 在 Windows 上运行 Alice 与 Bob

已解压 Windows 演示包时，直接从第 1 步开始。源码仓库不含可执行文件。在工程根目录安装好 Rust 的 MSVC 工具链、Visual Studio C++ 生成工具、Windows SDK、CMake 和 protoc 后，可执行 `cargo build --release --locked`，两个程序会生成在 `target/release/`。本机默认工具链为 GNU，使用 `cargo +stable-x86_64-pc-windows-msvc build --release --locked` 指定已安装的 Rust 1.95.0 MSVC，配合 protoc 35.1 完成构建。Android 使用独立的 protoc 37.1，详见 [Android Release](Android.md)。

1. 双击 `launch_server.cmd`，保留服务端控制台。脚本优先选择带网关的私有局域网 IPv4，未找到时使用 127.0.0.1。端口默认为 7443。
2. 双击两次 `launch_client.cmd`，分别选 1 和 2。也可在两个终端分别执行 `.\launch_client.cmd Alice` 与 `.\launch_client.cmd Bob`。Alice 为 1001（alice@example.test），Bob 为 1002（bob@example.test）。
3. 将服务端窗口中对应账号的临时验证码输入客户端，输入时不回显。75 秒内最多尝试 3 次。若过期，重新启动对应的客户端。演示不发送真实邮件。
4. 登录后输入一行文字并按回车，双方应立即看到同一条消息。输入 `/quit` 退出客户端，用 Ctrl+C 停止服务端。默认模式重启后清空消息。启用 MySQL 时，保持数据库和附件目录不变，重新登录后检查历史与附件能否取回。

多网卡时，在启动各窗口前设置同一组 `$env:RIPPLE_IP` 和 `$env:RIPPLE_PORT`。服务端启动时在脚本所在目录的 `.local/demo-tls/` 生成本机 CA 和服务器证书，地址变化时重新签发服务器证书。只把 `ca.pem` 传到另一台电脑或手机，核对控制台打印的 SHA-256 指纹。异机 CLI 还要把 `$env:RIPPLE_CA` 指向收到的公开 CA 文件。所有 `.key` 文件仅保留在服务器本机。

可用 `py -3 -B tools/check_demo.py` 对已编译程序执行本机回环测试。测试用临时端口和独立的 `.local/smoke-tls/`，检查两个启动脚本、验证码重试、双向 Unicode 文本收发及退出，不会关闭用户启动的服务。源码根目录和解压包均已通过该测试。另已验证旧版 CLI 连接新版服务端，以及两端各发 100 条时顺序一致、无重复，重新登录能补齐全部 200 条。

## 工程构成

| 组件 | 入口 | 作用 |
| --- | --- | --- |
| Rust 共享库 | [ripple-wire](../Protocol/rust/src/lib.rs) | [Protobuf 绑定入口](../Protocol/rust/build.rs)、[帧编解码](../Protocol/rust/src/codec.rs)、[异步读写](../Protocol/rust/src/frame.rs)、RPC 类型检查、TLS 配置 |
| Rust 服务端 | [ripple-server](../Server/README.md) | Tokio 连接管理、RPC 网关、会话、路由、推送及可选演示服务 |
| Windows CLI | [ripple-cli](../Client_Windows/src/main.rs) | `probe` 检查连接，`demo` 登录并收发文本、接收和保存附件 |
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
- 连接探测是一次性操作。正式账号的认证、重连和同步仍待接入。具体进度见 [开发交接](Handoff.md)。
