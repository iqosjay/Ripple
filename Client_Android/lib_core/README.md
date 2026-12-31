# Android 原生核心

应用在工作线程调用 [RippleCore.probe](src/main/java/com/roy/android/ripple/core/RippleCore.java)。传入单播 IPv4、1–65535 的端口、仅含一张 CA 公钥证书的 PEM（最多 64 KiB）和按网络字节序排列的 16 字节 UUIDv4 设备标识。局域网联调默认端口为 7444。

连接由共享 Rust 核心通过 Tokio 使用非阻塞 TCP。TCP 和 TLS 共用 10 秒超时，Hello 和 Ping 分别有 15 秒的完整请求与响应期限。仅信任本次导入的 CA，校验服务端证书链、有效期及 IP SAN，只允许 TLS 1.3 的 TLS_AES_256_GCM_SHA384。探测连接不携带登录凭证，收到匹配的 Pong 后关闭。会话控制器已纳入原生构建目标，探测不会启动、替换或清除用户会话。

| 返回值 | 含义 |
| --- | --- |
| 0 | Hello 和 Ping 均成功 |
| 1 | 地址、端口、设备标识或 CA 输入无效 |
| 2 | 建连或 I/O 失败 |
| 3 | 超时 |
| 4 | TLS 配置、握手或证书校验失败 |
| 5 | 帧长度、解码、版本、方法、请求号、响应内容或心跳不符合协议 |

## JNI 桥接

宿主 [App.onCreate](../app/src/main/java/com/roy/android/ripple/App.kt) 是应用内唯一的 `System.loadLibrary("ripple")` 入口。Java 桥接类不自行加载。独立测试宿主需在调用原生方法前准备好库。

[Java 接口](src/main/java/com/roy/android/ripple/core/)继续用 `static native` 声明入口。[Rust 模块](rust/src/)使用 `extern "system"` 和 `#[export_name = "Java_…"]` 直接导出 JNI 符号。静态方法先接收 `JNIEnv` 和 `JClass`，再接收与 Java 声明同序的参数。变更包名、参数、构造器或回调时，同时核对 Rust 入口、[R8 规则](consumer-rules.pro)与[宿主测试](#宿主回归测试)。

| Java 接口 | 实现与职责 |
| --- | --- |
| [RippleCore](src/main/java/com/roy/android/ripple/core/RippleCore.java) | [连接探测](rust/src/lib.rs)、[本机调试密码校验](rust/src/debug_password.rs) |
| [RippleClient](src/main/java/com/roy/android/ripple/core/RippleClient.java) | [连接与通知](rust/src/lib.rs)、[鉴权和用户资料](rust/src/auth.rs)、[会话和媒体](rust/src/messaging.rs) |
| [SessionController](src/main/java/com/roy/android/ripple/core/SessionController.java) | [会话状态机](rust/src/session.rs) |
| [SQLiteDatabase、SQLiteStatement、SQLiteCursor](src/main/java/com/roy/android/ripple/core/sqlite/) | [SQLite JNI](rust/src/jni_sqlite.rs) 管理线程内的数据库及语句句柄，通过 SQLite C 接口执行查询、绑定和读取 |

## 调试页密码

在工作线程调用 `RippleCore.verifyDebugPassword(byte[] input)`，只接受 6 位 ASCII 数字。调用方在 `finally` 中清空自己的字节数组，JNI 入口通过 `Zeroizing` 清空栈上的输入副本。原生层通过 [ring::pbkdf2::verify](rust/src/debug_password.rs) 校验 PBKDF2-HMAC-SHA256，沿用[校验数据](rust/src/debug_password_data.rs)中的 16 字节盐、600,000 次迭代和 32 字节派生值。普通构建只使用这组数据。需要更换时按[调试入口说明](../../Docs/Android.md#调试入口与会话边界)重新生成。

该密码仅限制本机调试页入口。服务端仍需独立完成用户认证和权限检查。客户端内置的校验值可能被提取，禁止复用账号密码或将调试页密码用于服务端授权。

## 原生传输分层

[Rust 适配器](rust/) 把 Java 参数转成 [Client_Core](../../Client_Core/) 的阻塞调用。应用在现有工作线程上使用同一组 Java 方法。Android 和 Windows 桌面共享请求构造、鉴权、TLS、同步和附件传输。Android 沿用 Reader 的 Java 数据库接口，密钥由 Android Keystore 保护。SQLite 的 JNI 实现与通信层一起编入 `libripple.so`。

| 层 | 职责 |
| --- | --- |
| [连接与句柄](rust/src/lib.rs) | 使用单调递增编号标识会话，避免把原生指针暴露给 Java。短暂锁定注册表即可取得独立的唤醒和取消信号，网络等待期间不占用注册表。 |
| [鉴权](rust/src/auth.rs) | 处理邮箱挑战、注册、密码登录、静默恢复、令牌刷新、用户资料与退出。敏感输入副本在使用后清零。 |
| [消息](rust/src/messaging.rs) | 按请求类型检查 Java 数组长度，处理私聊、群聊、联系人、草稿与媒体。传输时不持有数组数据指针。 |
| [消息同步](rust/src/delivery.rs) | 将共享核心的设备游标、私聊发件箱和撤回记录投影到 Android。 |
| [应答转换](rust/src/projection.rs) | 每行独立使用 JNI 局部引用帧。方法签名对应 [R8 规则](consumer-rules.pro)。 |
| [会话状态机](rust/src/session.rs) | 独立于连接处理临时断网、撤销、重试和迟到应答。只有主动退出或刷新明确被拒绝才清除登录状态。 |
| [共享传输](../../Client_Core/src/transport.rs) | 负责连接、TLS 1.3、请求响应匹配、超时、半帧续读与推送。四字节大端前缀只计算正文，初始上限为 1 MiB。详见[协议](../../Docs/Protocol.md)。 |

其他线程可用 `RippleClient.wake()` 唤醒等待，用 `cancelTransfer()` 请求停止传输。两者均不等待工作线程释放网络锁。收到首字节后，当前帧的 15 秒期限不会因分段或唤醒而延长。关闭连接时先取消传输并唤醒等待，再由工作线程释放连接。

## 邮箱会话

[RippleClient](src/main/java/com/roy/android/ripple/core/RippleClient.java) 在已校验证书的连接上执行[邮箱注册、重设密码与登录](../../Docs/Email.md)。注册使用 `requestCode` 和 `register`，重设密码使用 `requestResetCode` 和 `resetPassword`。两种验证码分别绑定用途，提交成功均不建立会话。重设后清除已记住的密码，返回登录页输入新密码。登录后可操作资料、联系人、好友私聊、群聊和媒体。

[私聊与群聊](../../Client_Core/src/chat.rs) 都支持按锚点定位、向前翻页和读取更近的消息。定位使用会话内消息 ID，不改变逐条已读状态。

## 私聊同步和发送状态

鉴权并安装设备密钥后调用 `configureDelivery(directory)`。目录位于应用的免备份区域，按账号、服务、设备和本次登录的数据密钥隔离。令牌刷新沿用原目录。退出时先结束旧连接的任务并关闭原生句柄，再清理对应目录。

先用联系人列表订阅变化，再调用 `poll()` 追赶进度，空闲时调用 `awaitUpdates(timeoutMs)`。共享核心在本地事务内保存每页变化和设备游标。Android 仍读取联系人、私聊摘要、群聊与历史页，并用 `deliveries()` 恢复原有气泡、排除撤回记录和清理附件缓存。

真人私聊的文本和上传完成的附件在封装后进入持久化发件箱。回包不明时保留原操作。服务器受理后，气泡显示带小勾的时钟，提交后才显示已发送。收到与会话、发送者和操作编号匹配的回显并写入加密历史，或处理完撤回标记后，调用 `acknowledgeDelivery(operation)` 核销。已确认失败的请求再次发送会使用新编号。重启后只有附件描述信息，若最终失败，需要重新选择原文件。

## 个人资料

服务端声明 `supports_profiles` 后，登录用户可用 `findUser(id)` 查询公开资料，或用 `updateProfile(operation, nickname, avatar, bio, gender)` 更新本人资料。成功后读取 `getProfile()`。昵称支持 1 至 32 个 Unicode 标量值，个签和性别分别最多 140 和 32 个。传入 `null` 保留对应字段，空头像字节数组表示移除，空个签或空性别字符串表示清空。JNI 区分空引用和零长度 UTF-8 数组。头像使用独立的 `FILE_PURPOSE_USER_AVATAR`，仅接受不超过 1 MiB 的 JPEG。用 `downloadAvatar(profile)` 下载时每块以用户 ID 和当前头像文件 ID 鉴权，完整校验 SHA-256 后交给应用。

`takeProfileChanges()` 取出连接上已合并的资料通知。没有通知时返回 `null`，否则提供访问范围失效标记和用户编号到最新版本的映射。接收方应在权限变化时丢弃失效视图，并在重连后重新读取可见状态。

[SessionController](src/main/java/com/roy/android/ripple/core/SessionController.java) 的生命周期独立于网络连接。由 [ChatPresenter](../app/src/main/java/com/roy/android/ripple/modules/chat/ChatPresenter.kt) 控制恢复、刷新和重试。设备端与服务端的凭证处理见 [安全说明](../../Docs/Security.md)。

## 私聊输入与录制状态

Layer 1 的 `RippleClient.setChatAction(peer, kind)` 由 [ChatPresenter](../app/src/main/java/com/roy/android/ripple/modules/chat/ChatPresenter.kt) 的连接循环串行调用。仅向真人私聊发送输入、录音、录像或停止状态，不携带正文。录制成功启动后才上报，草稿恢复和跨设备草稿同步不触发输入状态。持续活动每 3 秒刷新，最后一次编辑后 4 秒停止输入提示。离开会话、应用进入后台或录制结束时停止上报。

`takeChatActions()` 只取出共享核心已接收的状态，不主动发起网络请求。无变化时返回 `null`，其余情况按用户编号返回最新状态和剩余毫秒数。客户端使用单调时钟计算到期时间，收到停止通知或断线时立即清除提示。Ripple Bot 的思考状态只由服务端发出。上述状态不会写入本地历史、通知或会话凭据。

## 图片、音频和圆形视频

[媒体传输](../../Client_Core/src/media.rs) 复用已鉴权的 TLS 连接，单个文件为 1 字节至 16 MiB，按 64 KiB 分块。历史页和实时推送均只包含消息及附件元数据。通过 `Message.isImage()`、`isAudio()` 和 `isVideo()` 区分媒体类型，`getIdFile()` 和 `getSha256()` 返回副本。

| `sendMedia` 类型 | 参数 |
| --- | --- |
| `image/jpeg` | 宽、高均为 1–4096 像素，时长为 0 |
| `audio/mp4`、`audio/mpeg`、`audio/ogg`、`audio/aac`、`audio/wav`、`audio/flac`、`audio/webm`、`audio/3gpp`、`audio/opus` | 宽、高均为 0，时长为正整数毫秒 |
| `video/mp4` | 宽、高和时长均为 0。沿用 v1 的 `MessageBody.file`，由原生层固定文件名为 `round.mp4` |

圆形视频仅接受上述文件名和 MIME 类型的组合。`FileInfo` 不携带视频尺寸或时长，播放前应根据下载后的内容核实媒体信息。

- 上传使用通用文件名和完整数据的 SHA-256。重连重试时须传入相同的消息 UUIDv4、字节及元数据。`BeginUpload` 复用同一上传操作，通过 `GetUpload` 确认已有进度或已完成的文件。分块上传并完成后，核对服务端返回的文件信息再发送消息。
- `download(message)` 每块都附带原会话和消息 ID。收齐后校验偏移、长度、结束标记及 SHA-256，成功时返回字节数组。失败返回 `null`，在同一工作线程读取 `getDownloadStatus()`。原生层不落盘。
- 参数、类型、大小或上传摘要有误返回 `INVALID`。不支持的方法返回 `UNSUPPORTED`，服务容量不足返回 `UNAVAILABLE`。仅明确且不可重试的鉴权拒绝返回 `REJECTED`。连接中断、超时、TLS 或协议错误会关闭连接。
- `cancelTransfer()` 用于退出或销毁会话。取消标记保持到下次打开连接，在分块之间生效。若上传尚未完成，会尝试发送 `CancelUpload`。已经发出的消息不会撤回。

## 外部构建输入

Android 构建使用 SDK 37、最低 API 24、Java 11 源码级别、NDK 28.2.13676358、Rust stable 和 cargo-ndk 4.1.2。Gradle 运行在 JDK 17 或 21 上，启动 Android Studio 前需确保它能在 `PATH` 中找到 `cargo`。首次获取依赖需要访问 Cargo 源。

```powershell
rustup target add armv7-linux-androideabi aarch64-linux-android i686-linux-android x86_64-linux-android
cargo install cargo-ndk --version 4.1.2 --locked
```

[Gradle](build.gradle.kts) 依照 [rippleAbi](../gradle.properties) 调用 `cargo ndk`，指定最低系统版本 `-P 24`。默认四种 ABI 共用同一套输入。开发时可用 `-PrippleAbi=x86_64` 只编译模拟器版本。依赖由仓库根目录的 [Cargo.lock](../../Cargo.lock) 锁定。

- [协议构建脚本](../../Protocol/rust/build.rs) 调用仓库内的 [RL 编译器](../../Language/README.md) 将 [v1 契约](../../Protocol/ripple/v1/) 生成到 Cargo 的 `OUT_DIR`。
- [原生构建脚本](rust/build.rs) 用 `cc` 编译官方 SQLite 3.55.0 的 `sqlite3.c`，定义 `SQLITE_OMIT_LOAD_EXTENSION`、`SQLITE_SECURE_DELETE`、`SQLITE_TEMP_STORE=3` 和 `SQLITE_DQS=0`。Android 自动包含 SQLite，宿主测试通过 `host-sqlite` 启用。
- [ripple-android](rust/Cargo.toml) 直接生成名为 `ripple` 的 `cdylib`。Rust JNI、共享通信核心、ring、FFmpeg 音频 DSP 和 SQLite 在每种 Android ABI 下合为一份 `libripple.so`，使用 16 KiB 最大页对齐。Gradle 通过 `jniLibs` 打包，CameraX 和 WebRTC 的原生库另计。

## 原生依赖快速恢复

Windows x64 开发机从仓库根目录执行下列命令。默认使用仓库的[离线依赖包](../third_party/native-deps-windows-x64.zip)。只提取 SQLite 源码，四种 ABI 均可使用。

```powershell
powershell.exe -NoProfile -File .\Client_Android\tools\restore_native_deps.ps1
```

默认输出目录为 `.local/native-deps/`。目录结构如下。

```text
sqlite-amalgamation-3550000/sqlite3.c
sqlite-amalgamation-3550000/sqlite3.h
```

[恢复脚本](../tools/restore_native_deps.ps1)也支持官方压缩包。以下两种方式任选其一。

- 已有文件时，用 `-UseOfficialArchives` 读取 `.local/native-archives/` 中的 SQLite 压缩包。可通过 `-ArchiveDirectory` 更改缓存位置，单独使用该选项也会启用官方包模式。
- 允许联网时，用 `-Download` 启用官方包模式。脚本调用 `curl.exe` 下载缺少的压缩包，核对 SHA-256 后放入缓存。

恢复时先校验压缩包，再单独校验两个构建输入。现有文件不匹配时保留文件并报告错误，可改用空目录恢复。脚本的输出目录优先级为 `-Destination`、`RIPPLE_NATIVE_DEPS`、默认目录。Gradle 的输入目录优先级为属性 `rippleNativeDeps`、环境变量 `RIPPLE_NATIVE_DEPS`、默认目录。使用自定义路径时两者应指向同一绝对路径。直接运行 Cargo 时用 `RIPPLE_NATIVE_DEPS` 指定 SQLite 源码所在的依赖根目录。

### 官方发布包 SHA-256

| 发布包 | SHA-256 |
| --- | --- |
| [sqlite-amalgamation-3550000.zip](https://www.sqlite.org/2026/sqlite-amalgamation-3550000.zip) | `c3408626159420e3096ff78825648787eb92e3e1250ecbae1ea096cfeb1fd782` |

准备好工具后参阅 [Android 构建和签名](../../Docs/Android.md#release-构建和签名)。

## 宿主回归测试

以下示例从仓库根目录运行，使用 Windows x64 MSVC 工具链和完整 JDK，`JAVA_HOME` 指向 JDK 根目录。示例采用默认依赖目录和 Cargo 输出目录。

```powershell
cargo test --locked -p ripple-android
cargo test --locked -p ripple-android jvm_test::java_callbacks -- --ignored
cargo test --locked -p ripple-wire -p ripple-client-core
& .\Client_Android\lib_core\rust\tests\bridge_windows.ps1
```

Rust 测试覆盖 Android 静默登录、会话编号和邮箱地址边界。第二条测试命令单独运行[宿主 JVM 测试](rust/src/jvm_test.rs)，使用生产 Java 类并在开启 `-Xcheck:jni` 的 JVM 中检查构造器及回调，涵盖 129 个会话的列表、媒体、群成员、联系人和草稿。[Windows 桥接测试](rust/tests/bridge_windows.ps1) 通过 Cargo 构建宿主动态库，由 [Java 测试](rust/tests/java/BridgeTest.java) 直接调用 Rust JNI，检查会话恢复、邮箱校验、错误输入及连接关闭后的调用。这些检查无需手机或邮件服务。

### 可选的调试密码回归测试

若要用本机正确密码测试[真实校验逻辑](rust/src/debug_password.rs)，将 `RIPPLE_TEST_DEBUG_PASSWORD_FILE` 指向仅含六位 ASCII 数字的私有文件。末尾可附带一个 LF 或 CRLF，保留开头的零。请勿在命令行中传入密码内容或提交测试文件。常规测试使用独立的示例数据。此处单独运行需要本机文件的忽略用例。

```powershell
$env:RIPPLE_TEST_DEBUG_PASSWORD_FILE = (Resolve-Path '.local/debug-password.txt').Path
try {
    cargo test --locked -p ripple-android debug_password_private_fixture -- --ignored
} finally {
    Remove-Item Env:RIPPLE_TEST_DEBUG_PASSWORD_FILE
}
```

### 可选的 SQLite 检查

Windows 上启用 `host-sqlite`，在宿主生成带 SQLite JNI 的 `ripple.dll`。将 `RIPPLE_TEST_SQLITE_LIBRARY` 指向该 DLL 后运行 [ChatHistoryTest](../app/src/test/java/com/roy/android/ripple/modules/storage/ChatHistoryTest.kt)，覆盖真实 SQLite 的事务回滚、重启恢复和损坏处理。未提供该路径时，相应用例会跳过。

```powershell
cargo test --locked -p ripple-android --features host-sqlite
cargo build --locked -p ripple-android --features host-sqlite
$env:RIPPLE_TEST_SQLITE_LIBRARY = (Resolve-Path 'target/debug/ripple.dll').Path
.\Client_Android\gradlew.bat -p Client_Android :app:testDebugUnitTest --tests '*ChatHistoryTest'
```

## 联调验收

1. 检查 APK 内对应 ABI 的传输依赖已静态链接进 `libripple.so`，CameraX 和 WebRTC 的原生库独立打包。在同一局域网导入开发 CA，使用服务端证书 IP SAN 中的地址连接，预期返回 0。
2. 更换不匹配的 CA、过期证书、仅含 DNS SAN 的证书或只允许 TLS 1.2 的监听器，预期 TLS 失败。拒绝格式错误的 PEM 和设备 UUID。
3. 对照 [协议](../../Docs/Protocol.md) 模拟拆分头部、分段载荷及短写，完整合法响应仍成功。零长度、超过 1 MiB、错误响应号、错误类型或非法协商参数须拒绝。
4. 对端一直只发送部分数据时，完整帧期限到达后返回 3。反复测试成功与失败连接，检查文件描述符数量和现有账号状态。
