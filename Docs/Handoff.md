# 涟音 Ripple · 开发交接

**更新于 2026-12-24 · 聊天输入、表情、键盘切换与会话资料入口。** 开发分支为 `dev`，本次变更基于 `a0a8a1d`。用户确认以成品质量为先，数据库设计暂留 PostgreSQL，双账号演示仍使用内存。USB 手机 PJX110 已保留数据覆盖安装 Debug，侧栏调试入口和 TLS 探测已实测。

- [聊天页](Android.md#聊天输入与附件) 的三点和头像共用资料入口，已支持回车换行、录制图标动画、无边框波纹、按键盘高度切换表情面板。群聊按用户确认的范围只提供群资料界面、类型路由和数据接口。演示环境仍只有私聊。
- [App](../Client_Android/app/src/main/java/com/roy/android/ripple/App.kt) 统一加载原生库。AndroidX 处理返回，Gradle 生成五种语言配置，备份仅纳入外观偏好。尺寸换算移到 [utils/Dimensions.kt](../Client_Android/app/src/main/java/com/roy/android/ripple/utils/Dimensions.kt)。
- `ActivityLayout` 使用 `activities`、`Entry.activity`、`currentActivity` 和 `onActivityChanged`，设置类基类改为 `BaseSettingsActivity`。[RippleRoutes](../Client_Android/app/src/main/java/com/roy/android/ripple/RippleRoutes.kt) 统一标识和 ID 解析，15 个常量已补齐对齐的英文注释。`routes` 保留为重建虚拟 Activity 栈的标识序列。已按用户要求将当前调试密码写入 `DebugActivity.kt` 的源码注释，分享源码时可见，运行时仍由 C++ 验证。
- [服务端模块入口](../Server/README.md) 已按接入、网关、会话、推送、业务、仓库和文件存储分开。Rust 共用 [codec](../Protocol/rust/src/codec.rs) 和 [frame](../Protocol/rust/src/frame.rs)，Android [codec.h](../Client_Android/lib_core/src/main/cpp/transport/codec.h) 与 [codec.cpp](../Client_Android/lib_core/src/main/cpp/transport/codec.cpp) 已抽出。v1 契约未变。
- [DebugActivity](Android.md#调试入口与会话边界) 已接管服务器设置。Debug 和 Release 均在登录页或侧栏底部的版本号上 2 秒内连点 6 次，输入独立的六位调试密码，由 C++ 加盐派生后校验。已登录时只可查看、测试当前连接。变更地址、端口或 CA 需先退出登录。
- 侧栏头像和聊天栏头像分别打开本人和对方的 [ProfileActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/profile/ProfileActivity.kt)。虚拟页面路径保留用户 ID。演示版使用本地已知资料，正式用户资料接口待接入。
- [聊天页](Android.md) 的回形针只选图。输入为空时轻点右侧按钮切换语音和圆形视频，按住录制、在线松手发送、左滑取消、上滑锁定，锁定后可停止并预览。语音最长 5 分钟，视频最长 60 秒。圆形是显示效果，MP4 可能包含圆外画面。
- 侧栏「关于」打开独立 [AboutActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/AboutActivity.kt)。聊天页点笑脸可输入 [Telegram 内置静态表情](Emoji.md)。表情包已保留上游许可与出处，公开分发前需核对图像使用权。
- 演示服务复用 v1 附件接口，支持 64 KiB 分块、续传、逐块鉴权和 SHA-256 校验。单文件上限 16 MiB，两个账号合计最多 128 MiB。圆形视频沿用 `MessageBody.file` 和 `round.mp4`。Android 发送，CLI 通过 `/save 消息号 新文件路径` 保存。旧版不支持视频，请同步更新服务端和两端客户端。详见 [联调步骤](Connection.md)。

- [lib_core](../Client_Android/lib_core/README.md) 的三组桥接文件已按 `jni_ripple_core`、`jni_demo_client` 和 `jni_session_controller` 成对命名。DemoClient 新增发送媒体、下载和取消传输接口。所有构建配置和 ABI 共用 `Client_Android/lib_core/src/main/cpp/pb/` 下的 13 对 Protobuf 源文件和头文件，生成文件由 CMake 管理，Git 忽略。

- 仅点击侧栏「退出登录」需要原生弹窗确认。取消、返回和点按弹窗外均保留会话，主页返回键行为未变。侧栏和关于页共用 [LicensesActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/LicensesActivity.kt)，已加入 Telegram 许可入口。
- Windows 服务端、CLI 及解压包均已更新。[双账号演示](Connection.md) 使用进程内存，重启服务会清空聊天和会话。手机已保存源码目录的公开 CA。解压目录独立生成 CA，切换服务时需核对并重新导入。

- 消息由已鉴权的长连接推送，缺失时补拉。演示服务端通过 Hello 中的客户端版本 `0.1.1` 识别支持推送的客户端，沿用 v1 协议。Android 原生传输拆为 [事件循环、通道、TLS 连接及 RPC](../Client_Android/lib_core/src/main/cpp/transport/)，原生依赖默认读取 `.local/native-deps/`。
- Android 使用一个全局 Actionbar、三横菜单、DrawerLayout 和独立 [ThemeActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/)。白色为默认主色。已确认保留会话头像进入和返回聊天页的双向共享动画。日夜切换留在同一个窗口，夜晚铺开、白天收拢，侧栏和主题页均采用 Reader 的 DayNightDrawable，详见 [Android 界面](Android.md)。
- 已选定 `dist/Ripple-logo-options.png` 的 05 号方案。Android 启动图标采用紫色渐变、白色气泡和浅紫声波，提供普通、自适应和单色版本。应用内白色主题保持不变。

| 本机构建文件 | 用法 |
| --- | --- |
| `Client_Android/app/build/outputs/apk/debug/app-debug.apk` | ARM64 Debug，已覆盖安装到 PJX110，保留本机登录状态 |
| `Client_Android/app/build/outputs/apk/release/app-release.apk` | ARM64 Release，同一调试入口，使用 Reader 公开测试签名，未安装 |
| `dist/Ripple-0.1.0-Windows-x64.zip` | 解压到可写目录，先运行 `launch_server.cmd`，再运行两次 `launch_client.cmd`。本机已有解压版 `dist/Windows/` |
| `dist/Ripple-0.1.0-Android-deps-Windows-x64.zip` | 换机可选。解压到项目根目录的 `.local/`，得到 `.local/native-deps/`，随后按 [Android 构建步骤](Android.md) 配置环境 |
| `dist/SHA256SUMS.txt` | 两个压缩包的 SHA-256 摘要 |

## 新会话从这里开始

1. 读根目录 [AGENTS.md](../AGENTS.md)，核对本页和实际文件。当前用户指令优先。不同电脑上的绝对路径和 SDK 版本可能不同。
2. 确认本轮任务属于协议、服务端、Android 或 Windows CLI。先看下面对应的入口和验收条件，无需重做已确认的选型。
3. 开工前检查已有修改。每次任务有进展时及时更新本页，交付前写清已做、未做、验证范围、风险与下一步。只记录对下一位开发者有用的事实。

本工程自研代码注释统一使用英文，包括 Protobuf、SQL、脚本和行尾注释。文档用中文，界面按语言资源提供。文本为 UTF-8 无 BOM。用户未明确要求时不编译、不隐式触发编译、不提交 Git。

## 项目与边界

涟音是一个可自建服务的即时通信应用。首批客户端是原生 Android 和 Windows 命令行。服务端使用 Rust。Windows 桌面 GUI、iOS、macOS、Linux 和 Web 仅为预留目录，除非用户明确点名，否则不创建对应工程。

**最重要的需求变更**　服务器保存消息、附件、回执和同步事件。已经取消一小时投递期限、纯转发服务器、仅由原设备恢复历史三项旧设想。即使双方从未同时在线、旧手机损坏，新设备登录后仍应获取账号有权查看的全部未删除历史。

- 邮箱验证码登录，首次验证自动注册。一个账号可同时登录一台 Android 和一台 Windows CLI，新登录替换同平台旧会话。
- **静默登录是强制要求。** 已登录用户重启后直接进会话列表，禁止闪过登录页。后台先 `ResumeSession`，凭证明确被拒后才 `RefreshSession`。除从未登录外，仅用户主动退出，或服务端在刷新重试后仍明确拒绝鉴权，才进入登录页。断网、超时、TLS 失败和服务异常均保留主界面并重试。
- 扫码或手动添加联系人，接受申请后才能私聊和通话。群聊支持开放加入、申请审核、退出、解散及个人免打扰。仅可读取有效在群期间的消息。
- 消息包括文本、图片、语音、文件、系统事件和通话记录。Unicode 表情属于文本，@ 提及位置按 UTF-8 字节计。首版通话限一对一，使用 FFmpeg 和 Google WebRTC。
- 服务器落库算已发送，任一接收设备落库算已送达，实际看到某条消息才算已读。群消息仅作者能查该条消息的已读人数和名单。同步进度不能代替已读回执。
- 删除仅作用于本账号全部设备，离线端下次联网收敛。已删除内容不得从历史、事件重放或附件入口重新取回。其他用户的合法副本保留。
- 传输使用 TCP、TLS 1.3、AES-256-GCM、自研 RPC 与 Protobuf。4 字节大端长度只计算正文。服务端可以处理明文，尚未设计端到端加密。

## 当前工作区

| 方向 | 已经写入 | 仍需实现 |
| --- | --- | --- |
| 协议 | [13 份契约](../Protocol/ripple/v1/)，[Frame 与 41 对 RPC](../Protocol/ripple/v1/frame.proto)，[静态检查](../Protocol/tests/check_protocol.py)，[Rust 共享帧和 TLS](../Protocol/rust/src/lib.rs)，Android 与 Rust 已通过 Hello 和 Ping 联调 | 正式业务 RPC 联调 |
| 服务端 | [Tokio 服务入口](../Server/src/main.rs)、[网关与分派](../Server/src/gateway/gateway.rs)、[双账号演示](../Server/src/demo.rs)、[PostgreSQL 初始迁移](../Server/migrations/0001_ripple.sql)、[消息用例](../Server/tests/message_lifecycle.sql) | 邮件登录、正式会话、持久化、推送和文件服务。数据库尚未执行迁移 |
| Android | `app`、`lib_ktv`、`lib_common`、`lib_core` 四个模块，[调试页](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/debug/DebugActivity.kt)、[C++ 探测](../Client_Android/lib_core/src/main/cpp/transport/probe.cpp)、[静默登录控制器](../Client_Android/lib_core/src/main/cpp/session/session_controller.cpp)、[演示私聊与媒体](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/)、语言设置与帮助中心 | 正式邮箱登录、本地消息及附件持久化 |
| Windows CLI | [Rust 命令行入口](../Client_Windows/src/main.rs)、[probe](../Client_Windows/src/probe.rs)、[demo](../Client_Windows/src/demo.rs) 支持登录、收发文本、保存附件和退出 | 正式账号、静默恢复、持久化和同步 |

### 开发时查哪里

- [架构和联调顺序](Architecture.md) · [RPC 与帧格式](Protocol.md) · [消息和通话](Message.md) · [同步与删除](Synchronization.md)
- [登录、凭证和加密](Security.md) · [数据库事务边界](Database.md) · [Android 交互与参考代码](Android.md)
- Android 包名已确认 **`com.roy.android.ripple`**，最低 API 24。以 [Reader](https://github.com/iqosjay/Reader) 为准，使用 Material Design 2、VirtualActivity、MVP、纯 Kotlin 布局。主题、揭露动画、搜索及纵向 FAB 直接复用 Reader 的实现。扫码按 [MFA](https://github.com/iqosjay/MFA) 的 CameraX + ZXing。聊天布局与表情参考 Telegram，Material Design 2 优先。
- Android 的 `lib_core` 使用 C++17、非阻塞 TCP、epoll ET，所有原生依赖最终并入 `libripple.so`。SQLite 使用官方源码与 Reader 封装，AES-256-GCM 加密敏感字段。登录页进入调试页后可输入 IP 和端口，局域网调试无需 USB 转发。
- 仅参考 [nexus-proto](https://github.com/pinealctx/nexus-proto) 设计，保留 [README 致谢](../README.md)。不要复制该仓库代码、引入 gRPC 或改为会话级已读。私聊 ID 的高 32 位是较大用户 ID，低 32 位是较小用户 ID。

## 建议的下一个可验收步骤

本轮保留手机原有登录状态，未退出登录、修改配置或更换 CA。后续在未登录的测试环境核对登录页连点、旋转重建、导入证书、编辑地址及保存。随后核对侧栏与聊天头像打开的用户 ID、页面重建和返回时的共享头像动画。再复测首次授权、短按切换、按住松手、左滑取消、上滑锁定、预览后取消、相机切换、录制切后台及恢复。使用授权的测试素材核对圆形视频播放、语音试听、上传中断重连和新版 CLI 保存。联调需要启动新版演示服务并重新登录。

按 [局域网联调步骤](Connection.md) 可复测连接，探测流程不发验证码。演示模式以外的业务 RPC 仍返回 UNSUPPORTED_METHOD，不能据此清理会话。

复测时只使用明确指定的 USB 手机，禁止对公司电子秤安装或操作。演示会话仅在服务进程存活期间有效，重启服务后需要重新登录。

后续接入正式邮箱登录、PostgreSQL 持久化、Android 本地缓存、离线三天恢复、逐条跳读和本账号删除，再接入群组、附件、通话及正式 CLI 账号。上述顺序是开发建议，不改变用户之后指定的优先级。

## 检查记录

本轮已构建 ARM64 Debug 和 Release。18 项 Android JVM 测试、3 项宿主 CTest、五种语言资源检查及表情包校验通过。Debug Lint 为 0 错误、25 个警告，清单无警告。已核对两个 APK 的签名、16 KiB 对齐、29 个 JNI 导出、App 注册、语言配置及新旧系统备份规则。真机只安装 Debug，未实测旧系统、备份恢复和真实群服务。

PJX110 实测三点打开私聊对象资料、轻点录音与视频双向切换、数字输入后回车换行、表情分类与选中、插入和整字退格。初始输入框 40 dp，键盘有效高度 908 px，多行输入时切换前后底边差 0 px。覆盖安装后首次打开面板复用 908 px。后台终止进程后恢复原任务，资料页依次返回聊天和会话列表。测试草稿已清空，未录制、未发送。多行推送与历史回读由本机回环验证。

本轮 Rust x64 Release 工作区编译、41 项测试、Clippy 和格式检查通过。源码及解压包的两个 Windows 启动脚本通过本机回环联调。使用 `Client_Windows/tests/check_media.py --transport-only` 检查三类附件的分块续传、幂等、顺序推送、CLI 保存和防覆盖。使用不透明字节，不验证解码和播放。协议静态检查覆盖 126 个消息、13 个枚举和 41 对 RPC。Android C++ 编解码器宿主机 CTest 通过，使用真实 Protobuf 库并对齐双方 Ping 字节。

### 上一版调试入口

Android ARM64 Debug 与 Release 编译通过，已核对两个 APK 的 v2 签名、16 KiB 对齐、29 个 JNI 导出、调试入口、校验数据和表情资源。连点计数的 4 项 JVM 测试通过。Windows 宿主使用实际 Java、JNI 和 C++ 校验代码通过 9 项输入测试，覆盖正确、错误、空输入、长度异常、附加和内嵌空字节以及非数字。宿主的可选密码 CTest 同样通过。

PJX110 保留数据覆盖安装 Debug，冷启动 588 ms，直接进入会话列表。侧栏版本号点 5 次仍停留原页，2 秒内点 6 次出现密码框。核对了输入不足 6 位禁用验证、取消、错误重试、正确进入、切后台后弹窗关闭。调试页地址和端口只读。用本机非演示模式服务端验证 TLS、Hello、Ping，手机显示连接成功，随后已关闭临时服务。调试页退后台后结束进程再启动，恢复会话列表，未自动恢复调试权限。未在手机上测试 Release 或登录页编辑流程。

### 上一版资料页和按住录制

此前 Android `:app:assembleDebug`、Windows 服务端和 CLI x64 Release 编译成功。CameraX 与 `libripple.so` 均只打包 ARM64。已核对 APK v2 签名、16 KiB 对齐、28 个 JNI 导出、表情资源、五种语言资料和媒体文案、Windows 解压包与 ZIP 摘要。未安装、未启动程序、未执行测试。资料页导航、录制手势、视频播放和跨端收发尚未实测。

### 更早的表情和附件菜单

此前 `:app:assembleDebug` 成功，验证 APK v2 签名、16 KiB 对齐、28 个 JNI 导出、五种语言的新增文案、16 个表情资源文件及未压缩的 pack。JVM 使用实际 Kotlin 分段逻辑检查全部 3,739 个符号和相邻重复组合。服务端和 CLI Release 构建、27 项 Rust 测试、Clippy、格式与协议静态检查通过。[回环测试](../Client_Windows/tests/check_media.py) 用 Python 模拟 Android 协议端，JPEG、WAV 分块断线续传、幂等重试、顺序推送、CLI 逐字节保存、防覆盖和后续文字消息通过。

PJX110 覆盖安装后冷启动 431 ms，直接进入会话列表。实测侧栏「关于」进入「开源许可」再逐级返回，确认 Telegram 许可入口。进入聊天后打开面板、插入单个表情并退格清空，核对图片、音频文件和录制语音三个菜单项后关闭。未选择私人文件、未录音或发送消息，未实测手机端播放及媒体收发。

### 更早的验证

将 ARM64 Debug 缓存中的 26 个生成文件迁入 `src/main/cpp/pb/`，逐文件核对 SHA-256，`.cxx` 内已无协议生成源码。以现有文件还原 protoc 输出目录，使用 `cmake -P` 验证[整理脚本](../Client_Android/lib_core/cmake/collect_pb.cmake)首次写入和重复运行。44 处头文件引用均指向 `pb/`，重复运行保留文件摘要与时间戳。未调用 protoc 或编译器。图标已检查 XML、矢量轮廓、选稿色块和自适应安全区域。

PJX110 真机通过实际界面完成错误验证码拒绝、登录、进入聊天、与 Windows CLI 双向收发、头像进入与返回、侧栏打开。拆分 C++ 后 `:app:assembleDebug` 成功，覆盖安装保留数据。冷启动直接进入会话列表。APK 内的原生库经手机独立测试，覆盖推送、去重、重连、刷新重试和退出。10 秒等待在预设 125 ms 发出信号后于约 130 ms 返回。

侧栏连续三次日夜切换保持展开，抽查末帧未见闪屏。已实测主题预设切换、自定义主题保存和删除，并恢复白色主题。移植动态日夜图标后，实测侧栏、主题页各一次铺开与收拢，并复测进出聊天页时均只有一个顶部栏。另在手机上用已安装 APK 的绘制类对两个起点和两个方向各采样 69 帧，深色面积按预期单调变化，两份图标进度一致。

Rust Release 测试 23 项通过，格式、Clippy、根目录和解压包 CLI 双账号脚本通过。Windows 本机回环从发送端 CLI 标准输入到接收端输出，前后各 12 条，中位数从 716 ms 降至 0.59 ms，不代表手机网络延迟。200 条并发消息收发和重连无丢失或重复。另测旧 CLI 接入、半帧接收、设备绑定、令牌轮换和退出拒绝恢复。

12 月 24 日本机使用 Rust 1.95.0 MSVC、protoc 35.1 构建 Windows x64 Release。根目录及解压包均通过 `tools/check_demo.py`。另在默认端口、不指定参数的独立控制台中验证两个脚本、账号选择、双向收发及退出。测试服务已关闭。Android 的 8 个依赖压缩包已核对摘要，OpenSSL 静态库的 1,130 个对象均为 AArch64，CMake 配置和 Protobuf 目标构建通过。

真机已检查顶部栏、设置、语言、帮助及返回。用系统文件选择器导入公开 CA 并核对指纹。手机经 Wi-Fi 连接本机 Rust 服务成功，换用 IP 匹配但由另一 CA 签发的服务端证书时提示 TLS 验证失败，恢复原证书后重试成功。未使用 USB 端口转发。本轮未重建 Android Release，未逐一验证所有语言。

### 12 月 23 日原构建机记录

- 在工程根目录用 `py -3 -B Protocol/tests/check_protocol.py` 做静态检查，当前 126 个消息类型、13 个枚举和 41 对 RPC 通过。其他系统可用 `python3 -B`。该检查无需安装 Protobuf 工具链。
- 已核对工程文本的 UTF-8 无 BOM 编码、英文注释、本地文档链接、Android 包名及五种语言各 53 个资源键。帮助模型引用与 8 组问答一致。
- PostgreSQL 脚本仅做语法检查。独立解析器无法直接解析 `read_sync` 返回的自定义 schema 类型，检查该函数体时仅在内存中替换了返回类型的 schema。实际数据库行为仍须在独立测试库验证。
- Windows x64 上 `cargo build --release --locked`、格式、Clippy（警告视为错误）和 Release 测试均通过，15 项测试覆盖共享帧、CLI、服务端和演示逻辑。[本机联调脚本](../tools/check_demo.py) 在源码目录和解压包中均通过，覆盖 TLS、验证码输错重试、双账号登录、中文及表情收发和退出。另测 `probe` 正常往返及错误 CA 被拒。
- JBR 21 下 `:app:assembleRelease` 成功。APK 版本 0.1.0（1），minSdk 24，targetSdk 37。`apksigner` 验证 v2 签名通过，证书 SHA-256 与 Reader 一致。`zipalign` 的 16 KiB 检查通过。包内只有 `lib/arm64-v8a/libripple.so` 一个原生库，已检查 AArch64 架构、JNI 导出和系统动态依赖。当日 Release 未在设备上验证。

## 跨机器协作

Git 远端为 `git@github.com:iqosjay/Ripple.git`，开发分支为 `dev`。自研代码采用 [GPL-3.0-only](../LICENSE)。公司电脑拉取分支后按 [Windows 构建与联调](Connection.md) 和 [Android 原生依赖准备](../Client_Android/lib_core/README.md) 复现。本轮 Windows 上已完成 OpenSSL、Protobuf 和 Abseil 的 Android 交叉编译，无需 Linux。FFmpeg 和 WebRTC 尚未接入，构建条件待验证。

`.local/`、`dist/`、`target/` 和 Gradle 构建产物均不随 Git 同步。iOS、Linux、macOS、Web 四个预留目录仅放 `.gitkeep`。新电脑首次运行服务端会生成独立 CA，客户端需重新导入。Android Release 按项目所有者要求使用 Reader 已公开的 `roy_pub.jks` 及其公开 Gradle 配置，任何人均可使用该身份签名。不得将其用于服务端 TLS 或证明发布者身份。私人环境、验证码、会话凭证及本地 TLS 私钥均不入库。
