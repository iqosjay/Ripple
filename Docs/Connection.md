# v1 构建与连接联调

Android 和 CLI 都可单独验证 TLS、Hello 和 Ping。Windows 还提供一个独立的双账号演示，使用相同的传输协议和本机控制台验证码，无需邮件服务或数据库。

## 在 Windows 上运行 Alice 与 Bob

已解压 Windows 演示包时，直接从第 1 步开始。源码仓库不含可执行文件。在工程根目录安装好 Rust 的 MSVC 工具链、Visual Studio C++ 生成工具、Windows SDK、CMake 和 protoc 后，可执行 `cargo build --release --locked`，两个程序会生成在 `target/release/`。本次使用 Rust 1.96.0 与 PATH 中的 protoc 3.20.3。Android 使用独立的 protoc 37.1，详见 [Android Release](Android.md)。

1. 安装 Git for Windows 或在 PATH 提供 OpenSSL 3。双击 `launch_server.cmd`，保留服务端控制台。脚本优先选择带网关的私有局域网 IPv4，未找到时使用 127.0.0.1。端口默认为 7443。
2. 双击两次 `launch_client.cmd`，分别选 1 和 2。也可在两个终端分别执行 `.\launch_client.cmd Alice` 与 `.\launch_client.cmd Bob`。Alice 为 1001（alice@example.test），Bob 为 1002（bob@example.test）。
3. 将服务端窗口中对应账号的临时验证码输入客户端，输入时不回显。75 秒内最多尝试 3 次。若过期，重新启动对应的客户端。演示不发送真实邮件。
4. 登录后输入一行文字并按回车，另一端应在下一次轮询看到消息。输入 `/quit` 退出客户端，用 Ctrl+C 停止服务端。**重启服务端后所有演示消息清空**。这是当前演示的限制，正式版需按 [数据库方案](Database.md) 持久化。

多网卡时，在启动各窗口前设置同一组 `$env:RIPPLE_IP` 和 `$env:RIPPLE_PORT`。服务端启动时在脚本所在目录的 `.local/demo-tls/` 生成本机 CA 和服务器证书，地址变化时重新签发服务器证书。只把 `ca.pem` 传到另一台电脑或手机，核对控制台打印的 SHA-256 指纹。异机 CLI 还要把 `$env:RIPPLE_CA` 指向收到的公开 CA 文件。所有 `.key` 文件仅保留在服务器本机。

可用 `py -3 -B tools/check_demo.py` 对已编译程序执行本机回环测试。测试用临时端口和独立的 `.local/smoke-tls/`，检查验证码重试、双向 Unicode 文本收发及退出，不会关闭用户启动的服务。

## 工程构成

| 组件 | 入口 | 作用 |
| --- | --- | --- |
| Rust 共享库 | [ripple-wire](../Protocol/rust/src/lib.rs) | [Protobuf 绑定入口](../Protocol/rust/build.rs)、1 MiB 帧边界、RPC 类型检查、TLS 配置 |
| Rust 服务端 | [ripple-server](../Server/README.md) | Tokio 接入、Hello 分派、Ping 应答、资源限制和可选演示服务 |
| Windows CLI | [ripple-cli](../Client_Windows/src/main.rs) | `probe` 检查连接，`demo` 登录并收发文本 |
| Android | [LauncherActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/LauncherActivity.kt) | 服务器设置、CA 选择、语言和帮助。工作线程经 Java JNI 调用 C++ 非阻塞连接检查 |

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
3. Android 设备与电脑处在相同网段。在服务器设置界面填写同一个 IP 和端口，选择 CA，核对指纹后点击测试连接。系统请求局域网权限时予以允许。不依赖 USB 端口转发。
4. 预期两端都得到成功应答。CLI 应显示版本 1、最大帧长 1048576、心跳 30000 毫秒及本次 Ping 的实际耗时。此时未完成用户登录。

## 检查点

- [TLS 配置](../Protocol/rust/src/tls.rs) 限制为 TLS 1.3 和 TLS_AES_256_GCM_SHA384。错选 CA、证书无效或 IP 不匹配时，必须在 Hello 前失败，不允许跳过校验。
- 两端以请求号 1 发送 Hello。设备 ID 为 16 字节 UUIDv4，平台分别为 ANDROID 和 WINDOWS_CLI。CLI 的临时设备 ID 仅用于本次探测。
- 服务端确认支持 v1 后，客户端以请求号 2 发 Ping。只有收到对应的有效 Pong 才显示连接成功。仅 TCP 建连或 TLS 握手完成都不代表探测通过。
- [协议样例](Protocol.md) 中请求号 1 的 Ping 用于独立验证编码。它不能直接充当新连接的首帧。
- Hello 只协商协议，不授予账号权限。未实现的 RPC 返回 UNSUPPORTED_METHOD。不能将该错误作为静默登录失败或强制退出依据。
- 连接探测是一次性操作。正式账号的认证、重连和同步仍待接入。具体进度见 [开发交接](Handoff.md)。
