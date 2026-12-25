# Android 原生核心

应用在工作线程调用 [RippleCore.probe](src/main/java/com/roy/android/ripple/core/RippleCore.java)。传入单播 IPv4、1–65535 的端口、仅含一张 CA 公钥证书的 PEM（最多 64 KiB）和按网络字节序排列的 16 字节 UUIDv4 设备标识。局域网联调默认端口为 7443。

连接使用非阻塞 TCP 与 epoll ET。TCP 和 TLS 共用 10 秒超时，Hello 和 Ping 分别有 15 秒的完整请求与响应期限。仅信任本次导入的 CA，校验服务端证书链、有效期及 [IP SAN](https://docs.openssl.org/3.5/man3/X509_VERIFY_PARAM_set_flags/)，只允许 TLS 1.3 的 TLS_AES_256_GCM_SHA384。探测连接不携带登录凭证，收到匹配的 Pong 后关闭。会话控制器已纳入原生构建目标，探测不会启动、替换或清除用户会话。

| 返回值 | 含义 |
| --- | --- |
| 0 | Hello 和 Ping 均成功 |
| 1 | 地址、端口、设备标识或 CA 输入无效 |
| 2 | 建连或 I/O 失败 |
| 3 | 超时 |
| 4 | TLS 配置、握手或证书校验失败 |
| 5 | 帧长度、解码、版本、方法、请求号、响应内容或心跳不符合协议 |

## JNI 桥接

宿主 [App.onCreate](../app/src/main/java/com/roy/android/ripple/App.kt) 是应用内唯一的 `System.loadLibrary("ripple")` 入口。三个 Java 类不自行加载。独立测试宿主需在调用原生方法前准备好库。

每个 Java 类对应一对同名的 `jni_xxx.h` 和 `jni_xxx.cpp`，头文件声明导出函数，实现在同目录下。

| Java 类 | 头文件 | 实现 |
| --- | --- | --- |
| RippleCore | [jni_ripple_core.h](src/main/cpp/jni_ripple_core.h) | [jni_ripple_core.cpp](src/main/cpp/jni_ripple_core.cpp) |
| DemoClient | [jni_demo_client.h](src/main/cpp/session/jni_demo_client.h) | [jni_demo_client.cpp](src/main/cpp/session/jni_demo_client.cpp) |
| SessionController | [jni_session_controller.h](src/main/cpp/session/jni_session_controller.h) | [jni_session_controller.cpp](src/main/cpp/session/jni_session_controller.cpp) |

## 调试页密码

在工作线程调用 `RippleCore.verifyDebugPassword(byte[] input)`，传入 6 位 ASCII 数字。JNI 和 C++ 均检查长度，原生校验拒绝非数字字节。调用方在 `finally` 中清空自己的字节数组。JNI 使用有界的栈上副本，校验结束后立即清空副本。

[原生校验](src/main/cpp/debug_password.cpp) 使用已静态链接的 OpenSSL，以 16 字节盐和 600,000 次 PBKDF2-HMAC-SHA256 迭代派生 32 字节结果，用 `CRYPTO_memcmp` 做恒定时间比较。派生失败时拒绝访问，成功和失败路径均用 `OPENSSL_cleanse` 清空派生缓冲区。客户端只内置盐、迭代次数和校验值。

该密码仅限制本机调试页入口。服务端仍需独立完成用户认证和权限检查。客户端内置的校验值可能被提取，禁止复用账号密码或将调试页密码用于服务端授权。

## 原生传输分层

连接检查和演示会话共用以下传输实现，每条连接由一个工作线程串行操作。

| 层 | 职责 |
| --- | --- |
| [event_looper](src/main/cpp/transport/event_looper.cpp) | 在 epoll ET 上等待就绪事件，使用单调时钟计算剩余时间。独立的非阻塞 eventfd 保留等待前到达的唤醒信号。 |
| [channel](src/main/cpp/transport/channel.cpp) | 持有非阻塞 TCP 套接字，启用 TCP_NODELAY，订阅读写和对端关闭事件，通过 SO_ERROR 确认异步连接结果。 |
| [connection](src/main/cpp/transport/connection.cpp) | 用同一 IPv4 地址建立 TCP 连接并验证证书。负责 TLS 握手、短读短写和关闭，按 TLS 对象、套接字、事件循环的顺序释放资源。 |
| [codec](src/main/cpp/transport/codec.cpp) | 编解码 4 字节大端长度和 Protobuf `Frame`。校验版本、包类型、请求号格式、方法号和载荷分支。保留当前连接未收齐的帧。 |
| [rpc_session](src/main/cpp/transport/rpc_session.cpp) | 处理 Hello、Ping、超时及请求响应匹配。将等待响应期间到达的消息推送暂存到有界队列。 |

每条连接独享一个 [codec](src/main/cpp/transport/codec.h)。长度只计算正文，默认上限为 1 MiB，Hello 协商后可调低。`input()` 仅提供当前帧头或正文尚缺的缓冲区。每次读到数据后，`decode()` 接收实际字节数，收齐并校验后才交付帧。非法长度、无效 Protobuf 或不匹配的帧字段会终止该连接的编解码。详见 [帧格式](../../Docs/Protocol.md)。

其他线程可用 `DemoClient.wake()` 唤醒空闲等待，用 `cancelTransfer()` 请求停止当前连接上的媒体传输。两者都不会中断正在进行的 RPC。唤醒后即使先发送新请求，也会从原偏移继续读取尚未收齐的帧。收到首字节后，当前帧的 15 秒期限不会因分段或唤醒而延长。销毁会话时先取消传输并唤醒等待，再由工作线程关闭连接、释放原生对象。

## 邮箱与演示会话

[DemoClient](src/main/java/com/roy/android/ripple/core/DemoClient.java) 的演示验证码申请和提交使用同一条 TLS 连接。[邮箱模式](../../Docs/Email.md) 使用 ASCII 邮箱和服务端分配的账号 ID，邮件挑战仅用于注册，绑定同一平台与设备，连接中断时可用原操作 ID 重试。注册响应不含会话。登录使用独立的邮箱与密码接口。演示会话支持一对一文字、图片、音频和圆形视频消息。Java 和 C++ 之间用 UTF-8 字节数组传输文本和 MIME 类型。

Hello 保留客户端版本 `0.1.1` 以兼容旧版推送，并声明 `supports_message_events`。仅在服务端确认同一能力后才允许上报已读和请求删除。旧服务器继续支持消息收发，不会将双向删除降级为仅删除自己一侧。

[chat_sync](src/main/cpp/session/chat_sync.cpp) 按账号核对消息、回执、删除和内容已隐藏的事件。`getUpdates()` 返回的每个事件独占一个连续同步序号。消息 ID 仅用于标识会话内的消息，不能用来推进同步进度。`reportRead(ids)` 和 `deleteMessages(operation, ids, forEveryone)` 分别指定 1 至 256 个不同的消息 ID。删除重试沿用同一 UUIDv4，最终以账号事件为准。当前账号无权操作或目标不存在时分别返回 `PERMISSION_DENIED` 和 `NOT_FOUND`，不清除登录凭证。

## 个人资料

服务端声明 `supports_profiles` 后，演示账号可用 `findUser(id)` 查询公开资料，或用 `updateProfile(operation, nickname, avatar)` 更新本人资料。成功后读取 `getProfile()`。昵称支持 1 至 32 个 Unicode 码点。传入 `null` 保持对应字段，空头像字节数组表示移除。头像使用独立的 `FILE_PURPOSE_USER_AVATAR`，仅接受不超过 1 MiB 的 JPEG。用 `downloadAvatar(profile)` 下载时每块以用户 ID 和当前头像文件 ID 鉴权，完整校验 SHA-256 后交给应用。

首次同步和重新连接后使用 `poll(after)` 分页拉取历史。追平后调用 `awaitUpdates(after, timeoutMs)` 等待推送，按已处理的连续同步序号去重。序号跳跃、队列溢出或空闲超时时使用 `GetUpdates` 补齐。应用将空闲等待设为 20 秒。主动唤醒返回空页，不推进同步进度。

[SessionController](src/main/java/com/roy/android/ripple/core/SessionController.java) 的生命周期独立于网络连接。由 [ChatPresenter](../app/src/main/java/com/roy/android/ripple/modules/chat/ChatPresenter.kt) 控制恢复、刷新和重试。设备端与服务端的凭证处理见 [安全说明](../../Docs/Security.md)。

## 图片、音频和圆形视频

[media_transfer](src/main/cpp/session/media_transfer.cpp) 复用已鉴权的 TLS 连接，单个文件为 1 字节至 16 MiB，按 64 KiB 分块。历史页和实时推送均只包含消息及附件元数据。通过 `Message.isImage()`、`isAudio()` 和 `isVideo()` 区分媒体类型，`getIdFile()` 和 `getSha256()` 返回副本。

| `sendMedia` 类型 | 参数 |
| --- | --- |
| `image/jpeg` | 宽、高均为 1–4096 像素，时长为 0 |
| `audio/mp4`、`audio/mpeg`、`audio/ogg`、`audio/aac`、`audio/wav`、`audio/flac`、`audio/webm`、`audio/3gpp`、`audio/opus` | 宽、高均为 0，时长为正整数毫秒 |
| `video/mp4` | 宽、高和时长均为 0。沿用 v1 的 `MessageBody.file`，由原生层固定文件名为 `round.mp4` |

圆形视频仅接受上述文件名和 MIME 类型的组合。`FileInfo` 不携带视频尺寸或时长，播放前应根据下载后的内容核实媒体信息。

- 上传使用通用文件名和完整数据的 SHA-256。重连重试时须传入相同的消息 UUIDv4、字节及元数据。`BeginUpload` 复用同一上传操作，通过 `GetUpload` 确认已有进度或已完成的文件。分块上传并完成后，核对服务端返回的文件信息再发送消息。
- `download(message)` 每块都附带原会话和消息 ID。收齐后校验偏移、长度、结束标记及 SHA-256，成功时返回字节数组。失败返回 `null`，在同一工作线程读取 `getDownloadStatus()`。原生层不落盘。
- 参数、类型、大小或上传摘要有误返回 `INVALID`。不支持的方法返回 `UNSUPPORTED`，演示服务容量不足返回 `UNAVAILABLE`。仅明确且不可重试的鉴权拒绝返回 `REJECTED`。连接中断、超时、TLS 或协议错误会关闭连接。
- `cancelTransfer()` 用于退出或销毁会话。取消标记保持到下次打开连接，在分块之间生效。若上传尚未完成，会尝试发送 `CancelUpload`。已经发出的消息不会撤回。

## 外部构建输入

模块使用 SDK 37、最低 API 24、Java 11、NDK 28.2.13676358、CMake 3.22.1、C++17 与静态 libc++。app 和 lib_core 默认使用 [gradle.properties](../gradle.properties) 的 `armeabi-v7a,arm64-v8a,x86,x86_64` 一次生成兼容包。开发时可用 `-PrippleAbi=x86_64` 单独编译一个目标。Gradle 按优先级依次读取属性 `rippleNativeDeps`、环境变量 `RIPPLE_NATIVE_DEPS`、仓库根目录下的 `.local/native-deps/`。前两项需使用绝对路径。该目录需要以下内容。

```text
bin/protoc.exe                         Windows 宿主，其他系统放 bin/protoc
abseil-cpp-20250814.1/CMakeLists.txt   完整源码树
protobuf-37.1/CMakeLists.txt           完整源码树，包含 third_party/utf8_range
sqlite-amalgamation-3550000/           需要 sqlite3.c 和 sqlite3.h
openssl-3.5.10/<ABI>/include/openssl/  对应该 ABI 的安装头文件
openssl-3.5.10/<ABI>/lib/libssl.a
openssl-3.5.10/<ABI>/lib/libcrypto.a
```

宿主 protoc 与 Android 目标的 [Protobuf C++ 运行库必须来自相同版本](https://protobuf.dev/support/cross-version-runtime-guarantee/)。各 ABI 静态链接 Protobuf、utf8_range、Abseil、OpenSSL、SQLite 和 libc++。唯一打包的自研原生库是 `libripple.so`。配置过程不自动下载第三方源码或工具。

[共享协议](../../Protocol/ripple/v1/) 的 `*.pb.cc` 和 `*.pb.h` 统一放在 `src/main/cpp/pb/`，由各构建配置和 ABI 共用。CMake 将它们归入 `pb` 分组，C++ 使用 `#include "pb/frame.pb.h"`。生成文件由原生构建自动创建，不随 Git 提交。

宿主 protoc 以 `Protocol/` 为导入根目录，按构建类型和 ABI 在 `build/protobuf/` 下暂存输出。[整理脚本](cmake/collect_pb.cmake) 加锁写入共享目录，只改写 C++ 头文件引用，保留 `ripple/v1/*.proto` 描述符名称。内容未变时保留文件时间戳。

## 原生依赖快速恢复

Windows x64 开发机拉取代码后在仓库根目录执行一次。仅有 ARM64 输入的旧工程也请执行。

```powershell
powershell.exe -NoProfile -File .\Client_Android\tools\restore_native_deps.ps1
```

[恢复脚本](../tools/restore_native_deps.ps1) 先校验[基础依赖包](../third_party/native-deps-windows-x64-arm64.zip) 和[其余三种 ABI 的 OpenSSL](../third_party/openssl-3.5.10-android-extra.zip)，再用 .NET ZIP 读入 `.local/native-deps/`，只补缺失文件，保留已有文件和时间戳。脚本不会编译、联网或改变 SDK 设置。若本机已通过 `rippleNativeDeps` 或 `RIPPLE_NATIVE_DEPS` 覆盖默认路径，请核对其指向。已有同名文件版本不符时，先保留旧目录的副本，再在空目录中恢复。

基础包包含 protoc 37.1 Windows x64、Protobuf 37.1、Abseil 20250814.1、SQLite 3.55.0，以及按下文流程构建的 OpenSSL 3.5.10 ARM64 静态库和头文件。第三方许可随包保留。基础包 SHA-256 为 `17bfcb793d4e6e18091841ab7a9dcdb1ea8e5809930ca1c396fa651a5b8ad0d7`。补充包包含 ARMv7、x86、x86_64 的 OpenSSL 静态库、各自配置的头文件和许可，SHA-256 为 `a5c8ef5ad189dbe7bd6bdf5bb5acd97e29d41a74413ee2956c2c9ec1a5dfc8e5`。包内没有 Android SDK、NDK、CMake 或 Gradle 缓存。恢复后按 [Android 构建说明](../../Docs/Android.md#release-构建和签名) 打开工程。需要自行准备或核对来源时参考下文。

### 官方发布包 SHA-256

| 发布包 | SHA-256 |
| --- | --- |
| [sqlite-amalgamation-3550000.zip](https://www.sqlite.org/2026/sqlite-amalgamation-3550000.zip) | `c3408626159420e3096ff78825648787eb92e3e1250ecbae1ea096cfeb1fd782` |
| [openssl-3.5.10.tar.gz](https://github.com/openssl/openssl/releases/download/openssl-3.5.10/openssl-3.5.10.tar.gz) | `809c73022dfbda5dc7c6c6908cb838d59cbbace61c02f4e6b5cbf0b3c456ca03` |
| [abseil-cpp-20250814.1.tar.gz](https://github.com/abseil/abseil-cpp/releases/download/20250814.1/abseil-cpp-20250814.1.tar.gz) | `1692f77d1739bacf3f94337188b78583cf09bab7e420d2dc6c5605a4f86785a1` |
| [protobuf-37.1.tar.gz](https://github.com/protocolbuffers/protobuf/releases/download/v37.1/protobuf-37.1.tar.gz) | `860ce50b453364b758cec7edd13d9adbb999e00eca5a535bc5bbe5c0d2e7cb61` |
| [protoc-37.1-win64.zip](https://github.com/protocolbuffers/protobuf/releases/download/v37.1/protoc-37.1-win64.zip) | `45c8ba4bd45cee831504da9a1bd410e5c50e3a48bf658553de5586071e7640c0` |
| [protoc-37.1-linux-x86_64.zip](https://github.com/protocolbuffers/protobuf/releases/download/v37.1/protoc-37.1-linux-x86_64.zip) | `46f17ec11a31c78aee697c1e588924b8a3c85d72ffbd10690f6b617a331e4bd8` |
| [make-4.4.1-3-x86_64.pkg.tar.zst](https://repo.msys2.org/msys/x86_64/make-4.4.1-3-x86_64.pkg.tar.zst) | `af0bdba17f06fe037f0194069adaa31a8fe45f1a11381501896aea1fae37bd5d` |
| [perl-5.44.0-1-x86_64.pkg.tar.zst](https://repo.msys2.org/msys/x86_64/perl-5.44.0-1-x86_64.pkg.tar.zst) | `ac867944ae3ba31d50893acf8e77d03584cd8756a61d89778b8c8db8835e420b` |
| [Locale-Maketext-Simple-0.21.tar.gz](https://cpan.metacpan.org/authors/id/J/JE/JESSE/Locale-Maketext-Simple-0.21.tar.gz) | `b009ff51f4fb108d19961a523e99b4373ccf958d37ca35bf1583215908dca9a9` |
| [ExtUtils-MakeMaker-7.78.tar.gz](https://cpan.metacpan.org/authors/id/B/BI/BINGOS/ExtUtils-MakeMaker-7.78.tar.gz) | `43b33c20f8d82dba7cc48f8cd702f8fc9811e9d07880886dfd31b7077bd4a3a6` |

## Windows 从源码准备四种 ABI

**已有可信的依赖目录时**，直接复制整份 `.local/native-deps` 到新机器，执行第 3 步。该目录已被 Git 忽略。重新准备时从工程根目录开始，建议使用不含空格的短路径。以下命令只调整当前终端环境，使用 Git for Windows 2.53.0.windows.2 自带的 Perl 5.38.2 和支持 Zstandard 的 Windows `tar.exe`（本机 bsdtar 3.8.9）。

### 1. 在 PowerShell 下载、核对并解压

脚本直接读取上表，复用已下载的同名文件。离线时可把上述九个 Windows 所需的压缩包拷入 `.local/native-archives`。OpenSSL 的摘要针对源码包。为补齐 Git Bash 缺少的 make 和 Perl 模块，只提取 MSYS2 包的指定内容，不替换本机 Perl。

```powershell
$ErrorActionPreference = 'Stop'
$cache = '.local/native-archives'
$work = '.local/native-work'
$deps = '.local/native-deps'
New-Item -ItemType Directory -Force -Path $cache,$work,$deps | Out-Null
$rows = Get-Content -LiteralPath Client_Android/lib_core/README.md -Encoding UTF8
$count = 0
foreach ($row in $rows) {
  if ($row -notmatch '^\| \[([\w.-]+)\]\((https://[^)]+)\) \| `([0-9a-f]{64})` \|$') { continue }
  $name, $url, $sha = $Matches[1], $Matches[2], $Matches[3]
  if ($name -like '*-linux-*') { continue }
  $file = Join-Path $cache $name
  if (-not (Test-Path -LiteralPath $file)) {
    curl.exe -fsSL --retry 3 $url -o $file
    if ($LASTEXITCODE) { throw "Download failed for $name" }
  }
  if ((Get-FileHash -LiteralPath $file -Algorithm SHA256).Hash -ne $sha) { throw "SHA-256 mismatch for $name" }
  switch -Wildcard ($name) {
    'make-*' { tar.exe -xf $file -C $work usr/bin/make.exe }
    'perl-*' { tar.exe -xf $file -C $work usr/share/perl5/core_perl }
    'openssl-*' { tar.exe -xf $file -C $work }
    'Locale-*' { tar.exe -xf $file -C $work }
    'ExtUtils-*' { tar.exe -xf $file -C $work }
    default { tar.exe -xf $file -C $deps }
  }
  if ($LASTEXITCODE) { throw "Extraction failed for $name" }
  ++$count
}
if ($count -ne 9) { throw 'Check the package table' }
```

### 2. 在 Git Bash 交叉编译 OpenSSL

将 `ANDROID_NDK_ROOT` 改为本机 NDK 的 Git Bash 路径。显式指定 Clang 的目标，避免为每个源文件启动一次包装脚本。使用 [Android 配置](https://github.com/openssl/openssl/blob/openssl-3.5.10/NOTES-ANDROID.md) 时，NDK 与 Configure 均定义 API 24，可能出现同值宏重定义警告。仅构建静态库，无需向设备或系统目录安装文件。

```bash
set -eu
export ANDROID_NDK_ROOT=/e/SDK/Android/ndk/28.2.13676358
work="$PWD/.local/native-work"
root="$PWD"
export PATH="$work/usr/bin:$ANDROID_NDK_ROOT/toolchains/llvm/prebuilt/windows-x86_64/bin:/usr/bin:$PATH"
export PERL5LIB="$work/Locale-Maketext-Simple-0.21/lib:$work/ExtUtils-MakeMaker-7.78/lib:/usr/lib/perl5/core_perl:/usr/share/perl5/core_perl:$work/usr/share/perl5/core_perl"
export TMPDIR="$work/tmp" TEMP="$work/tmp" TMP="$work/tmp"
mkdir -p "$TMPDIR"
for abi in armeabi-v7a arm64-v8a x86 x86_64; do
  case "$abi" in
    armeabi-v7a) target=android-arm; arch=armv7a-linux-androideabi24;;
    arm64-v8a)   target=android-arm64; arch=aarch64-linux-android24;;
    x86)         target=android-x86; arch=i686-linux-android24;;
    x86_64)      target=android-x86_64; arch=x86_64-linux-android24;;
  esac
  dest="$root/.local/native-deps/openssl-3.5.10/$abi"
  build="$(mktemp -d "$work/ssl-$abi-XXXXXX")"
  mkdir -p "$dest/include/openssl" "$dest/lib"
  tar -xzf "$root/.local/native-archives/openssl-3.5.10.tar.gz" -C "$build"
  cd "$build/openssl-3.5.10"
  perl ./Configure "$target" -D__ANDROID_API__=24 -fPIC no-shared no-module no-tests no-zlib \
    --libdir=lib --prefix=/system/etc/ripple --openssldir=/system/etc/ripple/ssl
  make -j8 "CC=clang --target=$arch" build_libs
  cp include/openssl/*.h "$dest/include/openssl/"
  cp libcrypto.a libssl.a "$dest/lib/"
  llvm-readelf -h libcrypto.a libssl.a | grep 'Machine:' | sort | uniq -c
done
```

每次迭代的库应只出现当前目标对应的机器类型。按上面的顺序依次为 ARM、AArch64、Intel 80386、Advanced Micro Devices X86-64。若缺少 `Pod/Usage.pm`，检查 `PERL5LIB` 末尾的 MSYS2 纯 Perl 模块路径。若已生成 `configdata.pm` 但尚未生成 Makefile，修正路径后可执行 `perl configdata.pm`，再从 make 继续。

### 3. 从仓库根目录核对宿主工具

```powershell
& ./.local/native-deps/bin/protoc.exe --version
```

预期输出 `libprotoc 37.1`。默认目录无需额外设置，可直接用 Android Studio 打开 `Client_Android`。如需使用其他目录，可在用户级 `~/.gradle/gradle.properties` 设置 `rippleNativeDeps`，使用本机绝对路径和正斜杠。换机后不要复用旧项目的 `.cxx` 构建缓存。

## 宿主编解码测试

在已配置 MSVC x64、CMake 和 Ninja 的 Developer PowerShell 中，从工程根目录运行以下命令。宿主目标复用 Android 的编解码实现和生成的 Protobuf 源文件，无需手机、服务器或 Android OpenSSL 库。

```powershell
$deps = (Resolve-Path '.local/native-deps').Path
$build = 'Client_Android/lib_core/build/codec-host'
cmake.exe -S Client_Android/lib_core -B $build -G Ninja -DCMAKE_BUILD_TYPE=Debug -DCMAKE_C_COMPILER=cl -DCMAKE_CXX_COMPILER=cl "-DRIPPLE_NATIVE_DEPS:PATH=$deps"
cmake.exe --build $build --target ripple_codec_test --parallel 8
ctest.exe --test-dir $build --output-on-failure
```

[测试源码](src/test/cpp/codec_test.cpp) 对照 [Rust 的 Ping 向量](../../Protocol/rust/tests/framing.rs)，覆盖逐字节接收、分段期间发送、连续帧、未知字段、协商上限、1 MiB 边界、非法长度、帧字段冲突、跨账号回执、删除应答和混合事件的连续性。

### 可选的调试密码回归测试

该测试默认关闭。启用时需要宿主机的 OpenSSL 3 开发头文件和 Crypto 库。沿用上一步的构建目录，将环境变量 `RIPPLE_TEST_DEBUG_PASSWORD_FILE` 设为本机私有输入文件的绝对路径。文件只含正确的 6 位 ASCII 数字，末尾可有一个 LF 或 CRLF。不要提交输入文件，也不要在命令行传入密码内容。

```powershell
cmake.exe -S Client_Android/lib_core -B $build "-DRIPPLE_TEST_DEBUG_PASSWORD_FILE:FILEPATH=$env:RIPPLE_TEST_DEBUG_PASSWORD_FILE"
cmake.exe --build $build --target ripple_debug_password_test
ctest.exe --test-dir $build -R '^ripple_debug_password$' --output-on-failure
```

CMake 和 CTest 只记录文件路径。[测试程序](src/test/cpp/debug_password_test.cpp) 运行时读取输入，直接调用 Android 使用的 `verify_debug_password()`。它检查正确输入、单个数字变化、空值、长度不足或超出、非数字、末尾及中间的 NUL 字节。程序退出前清空输入缓冲区，失败信息不含密码。用 `cmake.exe -S Client_Android/lib_core -B $build -U RIPPLE_TEST_DEBUG_PASSWORD_FILE` 可关闭该测试。

## 宿主登录与 SQLite 检查

CMake 的 `ripple_login_identity_test` 目标验证邮箱规范、测试账号隔离和用户 ID。使用上述宿主测试工程时，设置 `-DRIPPLE_TEST_SQLITE_JNI=ON` 并提供 JDK 的 JNI 头文件，构建 `ripple_sqlite_jni`。运行 Android 单元测试前把环境变量 `RIPPLE_TEST_SQLITE_LIBRARY` 设为生成的宿主动态库绝对路径，以验证真实 SQLite 的事务回滚、重启恢复和损坏处理。旧版依赖压缩包没有 SQLite，需单独补齐上表中的 SQLite 源码包。

## 联调验收

1. 检查 APK 内对应 ABI 的传输依赖已静态链接进 `libripple.so`，CameraX 的原生库独立打包。在同一局域网导入开发 CA，使用服务端证书 IP SAN 中的地址连接，预期返回 0。
2. 更换不匹配的 CA、过期证书、仅含 DNS SAN 的证书或只允许 TLS 1.2 的监听器，预期 TLS 失败。拒绝格式错误的 PEM 和设备 UUID。
3. 对照 [协议](../../Docs/Protocol.md) 模拟拆分头部、分段载荷及短写，完整合法响应仍成功。零长度、超过 1 MiB、错误响应号、错误类型或非法协商参数须拒绝。
4. 对端一直只发送部分数据时，完整帧期限到达后返回 3。反复测试成功与失败连接，检查文件描述符数量和现有账号状态。
