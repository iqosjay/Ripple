# 涟音 Ripple · 开发交接

**更新于 2026-12-24 · 邮箱登录、会话恢复和 Android 加密缓存。** 本轮基于 `dev` 的 MySQL 私聊里程碑 `949a538`，提交前已完成编译复核。用户已将邮箱登录提前，选用腾讯云邮件推送与独立发信子域名。

- [邮箱模式](Email.md) 使用独立 MySQL 库，支持首次验证注册、同平台会话替换、重启恢复、刷新与退出。Android 默认显示邮箱登录，Windows CLI 的 `login` 可验证资料并退出。新账号的会话列表为空，好友和真实账号私聊尚未接入。
- 已在共享主机准备独立服务用户、受限配置目录、腾讯云 SDK、配置工具、独立鉴权库和五张空表。仅完成离线检查，未部署 Rust 服务、开放端口、修改 DNS、开通付费服务或对外发信。原网站、魔塔及其数据库保持不变。
- [演示账号](Connection.md) 仍可聊天。启用 [MySQL](Database.md#初始化与启动) 可持久化消息、双方副本、同步位置和上传进度。另执行 `0003` 并配置专用密钥可恢复演示 Android 会话。默认内存模式重启仍需重新登录。服务端消息和附件尚未加密落盘，仅限隔离联调。
- Android 使用 [SQLite 加密缓存](Android.md) 持久化演示私聊和同步游标，只保存附件引用。本轮仅本机测试，未操作手机。千人在线尚未压测，参阅[共享主机试运行建议](Architecture.md#共享主机试运行建议)。

<details>
<summary>已有功能与工程约定</summary>

- `VirtualActivity`、`BaseActivity<P>` 和 `BaseSettingsActivity<P>` 均为空构造。13 个具体页面通过 `route`、`presenter`、`titleRes` 提供页面配置，业务参数仍由具体页面接收。
- [聊天页](Android.md#聊天输入与附件) 的三点和头像共用资料入口，已支持回车换行、录制图标动画、无边框波纹、按键盘高度切换表情面板。群聊按用户确认的范围只提供群资料界面、类型路由和数据接口。演示环境仍只有私聊。
- [App](../Client_Android/app/src/main/java/com/roy/android/ripple/App.kt) 统一加载原生库。AndroidX 处理返回，Gradle 生成五种语言配置，备份仅纳入外观偏好。尺寸换算移到 [utils/Dimensions.kt](../Client_Android/app/src/main/java/com/roy/android/ripple/utils/Dimensions.kt)。
- `ActivityLayout` 使用 `activities`、`Entry.activity`、`currentActivity` 和 `onActivityChanged`，设置类基类改为 `BaseSettingsActivity`。[RippleRoutes](../Client_Android/app/src/main/java/com/roy/android/ripple/RippleRoutes.kt) 统一标识和 ID 解析，15 个常量已补齐对齐的英文注释。`routes` 保留为重建虚拟 Activity 栈的标识序列。已按用户要求将当前调试密码写入 `DebugActivity.kt` 的源码注释，分享源码时可见，运行时仍由 C++ 验证。
- [服务端模块入口](../Server/README.md) 已按接入、网关、会话、推送、业务、仓库和文件存储分开。Rust 共用 [codec](../Protocol/rust/src/codec.rs) 和 [frame](../Protocol/rust/src/frame.rs)，Android [codec.h](../Client_Android/lib_core/src/main/cpp/transport/codec.h) 与 [codec.cpp](../Client_Android/lib_core/src/main/cpp/transport/codec.cpp) 已抽出。v1 契约未变。
- [DebugActivity](Android.md#调试入口与会话边界) 已接管服务器设置。Debug 和 Release 均在登录页或侧栏底部的版本号上 1.2 秒内连点 5 次，输入独立的六位调试密码，由 C++ 加盐派生后校验。弹窗自动调起数字键盘，不提供取消按钮，返回键和点击外部均不能取消。切到后台清空输入，回到原入口重新验证。已登录时允许临时编辑 IP 和端口，使用当前 CA 和临时设备 UUID 测试连接，「测试连接」不写配置。「保存」在未登录时立即生效，已登录时保存的新地址会弹出「稍后」「退出」。稍后继续使用当前连接，退出登录后才启用新地址。更换 CA 仍需先退出登录。
- 侧栏头像和聊天栏头像分别打开本人和对方的 [ProfileActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/profile/ProfileActivity.kt)。私聊的头像和三点菜单进入资料页时，最终按用户要求只保留头像双向共享动画，昵称不参与。虚拟页面路径保留用户 ID。演示版使用本地已知资料，正式用户资料接口待接入。
- [聊天页](Android.md) 的回形针只选图。输入为空时轻点右侧按钮切换语音和圆形视频，按住录制、在线松手发送、左滑取消、上滑锁定，锁定后可停止并预览。语音最长 5 分钟，视频最长 60 秒。圆形是显示效果，MP4 可能包含圆外画面。
- 侧栏「关于」打开独立 [AboutActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/AboutActivity.kt)。聊天页点笑脸可输入 [Telegram 内置静态表情](Emoji.md)。表情包已保留上游许可与出处，公开分发前需核对图像使用权。
- 演示服务复用 v1 附件接口，支持 64 KiB 分块、续传、逐块鉴权和 SHA-256 校验。单文件上限 16 MiB，两个账号合计最多 128 MiB。圆形视频沿用 `MessageBody.file` 和 `round.mp4`。Android 发送，CLI 通过 `/save 消息号 新文件路径` 保存。旧版不支持视频，请同步更新服务端和两端客户端。详见 [联调步骤](Connection.md)。

- [lib_core](../Client_Android/lib_core/README.md) 的桥接文件按 `jni_ripple_core`、`jni_demo_client`、`jni_session_controller` 和 `jni_sqlite` 成对命名。DemoClient 新增发送媒体、下载和取消传输接口。所有构建配置和 ABI 共用 `Client_Android/lib_core/src/main/cpp/pb/` 下的 13 对 Protobuf 源文件和头文件，生成文件由 CMake 管理，Git 忽略。

- 侧栏「退出登录」使用原生确认框。取消、返回和点按弹窗外均保留会话，主页返回键行为未变。侧栏和关于页共用 [LicensesActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/LicensesActivity.kt)，已加入 Telegram 许可入口。
- 本机 Rust Release 已更新，使用根目录启动脚本。旧 Windows 压缩包及解压目录未重新打包，不含此次 MySQL 变更。手机已保存源码目录的公开 CA。切换到独立生成 CA 的环境需重新核验并导入。

- 消息由已鉴权的长连接推送，缺失时补拉。演示服务端通过 Hello 中的客户端版本 `0.1.1` 识别支持推送的客户端，沿用 v1 协议。Android 原生传输拆为 [事件循环、通道、TLS 连接及 RPC](../Client_Android/lib_core/src/main/cpp/transport/)，原生依赖默认读取 `.local/native-deps/`。
- Android 使用一个全局 Actionbar、三横菜单、DrawerLayout 和独立 [ThemeActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/)。白色为默认主色。已确认保留会话头像进入和返回聊天页的双向共享动画。日夜切换留在同一个窗口，夜晚铺开、白天收拢，侧栏和主题页均采用 Reader 的 DayNightDrawable，详见 [Android 界面](Android.md)。
- 已选定 `dist/Ripple-logo-options.png` 的 05 号方案。Android 启动图标采用紫色渐变、白色气泡和浅紫声波，提供普通、自适应和单色版本。应用内白色主题保持不变。

</details>

| 本机构建文件 | 用法 |
| --- | --- |
| `Client_Android/app/build/outputs/apk/debug/app-debug.apk` | ARM64 Debug，含邮箱入口与 SQLite，本轮未安装 |
| `Client_Android/app/build/outputs/apk/release/app-release.apk` | ARM64 Release，同一调试入口，使用 Reader 公开测试签名，未安装 |
| `dist/Ripple-0.1.0-Windows-x64.zip` | 解压到可写目录，先运行 `launch_server.cmd`，再运行两次 `launch_client.cmd`。本机已有解压版 `dist/Windows/`，仅含旧内存演示 |
| `dist/Ripple-0.1.0-Android-deps-Windows-x64.zip` | 旧版依赖包不含 SQLite。解压到 `.local/` 后按 [原生依赖说明](../Client_Android/lib_core/README.md) 补齐并验证摘要 |
| `dist/SHA256SUMS.txt` | 两个压缩包的 SHA-256 摘要 |

## 新会话从这里开始

1. 读根目录 [AGENTS.md](../AGENTS.md)，核对本页和实际文件。当前用户指令优先。不同电脑上的绝对路径和 SDK 版本可能不同。
2. 确认本轮任务属于协议、服务端、Android 或 Windows CLI。先看下面对应的入口和验收条件，无需重做已确认的选型。
3. 开工前检查已有修改。每次任务有进展时及时更新本页，交付前写清已做、未做、验证范围、风险与下一步。只记录对下一位开发者有用的事实。

本工程自研代码注释统一使用英文，包括 Protobuf、SQL、脚本和行尾注释。文档用中文，界面按语言资源提供。文本为 UTF-8 无 BOM。用户未明确要求时不编译、不隐式触发编译、不提交 Git。

## 项目与边界

涟音是一个可自建服务的即时通信应用。首批客户端是原生 Android 和 Windows 命令行。服务端使用 Rust。Windows 桌面 GUI、iOS、macOS、Linux 和 Web 仅为预留目录，除非用户明确点名，否则不创建对应工程。

**最重要的需求变更**　服务器保存消息、附件、回执和同步事件。已经取消一小时投递期限、纯转发服务器、仅由原设备恢复历史三项旧设想。即使双方从未同时在线、旧手机损坏，新设备登录后仍应获取账号有权查看的全部未删除历史。

- 邮箱验证码登录已提前。首次验证自动注册。一个账号可同时登录一台 Android 和一台 Windows CLI，新登录替换同平台旧会话。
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
| 服务端 | [Tokio 服务入口](../Server/src/main.rs)、[网关与分派](../Server/src/gateway/gateway.rs)、[双账号演示](../Server/src/demo.rs)、[MySQL 迁移](../Server/migrations/mysql/)、[持久化回归](../tools/check_mysql.py)、[邮箱登录](../Server/src/service/email_auth.rs)、[持久会话](../Server/src/session/durable.rs) | 云端实际投递、真实用户私聊、多端同步、回执、删除与消息和附件存储加密 |
| Android | `app`、`lib_ktv`、`lib_common`、`lib_core` 四个模块，[调试页](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/debug/DebugActivity.kt)、[C++ 探测](../Client_Android/lib_core/src/main/cpp/transport/probe.cpp)、[静默登录控制器](../Client_Android/lib_core/src/main/cpp/session/session_controller.cpp)、[演示私聊与媒体](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/)、邮箱登录与加密消息缓存 | 真机登录与冷启动验证、真实用户私聊、附件本地持久化 |
| Windows CLI | [Rust 命令行入口](../Client_Windows/src/main.rs)、[probe](../Client_Windows/src/probe.rs)、[demo](../Client_Windows/src/demo.rs) 支持双账号收发和保存附件，[login](../Client_Windows/src/login.rs) 可核验邮箱登录 | 真实用户聊天、静默恢复、持久化和同步 |

### 开发时查哪里

- [架构和联调顺序](Architecture.md) · [RPC 与帧格式](Protocol.md) · [消息和通话](Message.md) · [同步与删除](Synchronization.md)
- [登录、凭证和加密](Security.md) · [数据库事务边界](Database.md) · [Android 交互与参考代码](Android.md)
- Android 包名已确认 **`com.roy.android.ripple`**，最低 API 24。以 [Reader](https://github.com/iqosjay/Reader) 为准，使用 Material Design 2、VirtualActivity、MVP、纯 Kotlin 布局。主题、揭露动画、搜索及纵向 FAB 直接复用 Reader 的实现。扫码按 [MFA](https://github.com/iqosjay/MFA) 的 CameraX + ZXing。聊天布局与表情参考 Telegram，Material Design 2 优先。
- Android 的 `lib_core` 使用 C++17、非阻塞 TCP、epoll ET，所有原生依赖最终并入 `libripple.so`。SQLite 使用官方源码与 Reader 封装，AES-256-GCM 加密敏感字段。登录页进入调试页后可输入 IP 和端口，局域网调试无需 USB 转发。
- 仅参考 [nexus-proto](https://github.com/pinealctx/nexus-proto) 设计，保留 [README 致谢](../README.md)。不要复制该仓库代码、引入 gRPC 或改为会话级已读。私聊 ID 的高 32 位是较大用户 ID，低 32 位是较小用户 ID。

## 建议的下一个可验收步骤

1. 按[邮件接入步骤](Email.md)完成腾讯云发信域名验证、发件地址和模板审核。凭据由管理员通过服务器交互工具录入。获得明确授权后再部署服务和验证真实投递。
2. 在指定 USB 手机上验证邮箱登录、Keystore、冷启动恢复、断网重试与切换账号。复测调试页地址生效时机以及录制、取消、预览和续传。禁止操作公司电子秤。
3. 接入好友关系与真实账号私聊，验证多设备离线补拉、逐条跳读、本账号删除及存储加密。群组、附件容量扩展及通话仍待开发。

## 检查记录

### 12 月 24 日 邮箱与会话恢复

- 提交前复核通过。Windows 服务端与 CLI Release 编译、47 项 Rust 测试、Clippy、格式、协议和 6 项邮件离线测试通过。两个启动脚本通过本机回环登录、文本收发与退出，三类附件通过续传、幂等、推送和保存检查，未验证媒体解码。Android ARM64 Debug 与 Release 编译、46 项 JVM 测试、登录身份 CTest、签名与 16 KiB 对齐均通过。Lint 仍为 0 错误、25 个警告。本次复核未重跑独立 MySQL 联调。

- Rust 工作区 Release 构建、47 项测试和 Clippy 通过。腾讯云 SDK 离线测试 6 项通过。使用 [回环收件模拟](../tools/check_email.py) 与独立 MySQL 8.4.13 库验证自动注册、验证码尝试限制、设备绑定、登录重试、重启恢复、重复刷新、退出撤销及 CLI 登录核验。等过 60 秒冷却期后重新登录，用户 ID 不变，原 Android 会话失效。
- [演示回归](../tools/check_mysql.py) 使用 `--sessions --bulk` 验证会话跨进程恢复和撤销，追加 4,100 条并重试 68 次，重启共恢复 4,103 条。本机临时 MySQL 已关闭，测试目录已移入回收站。
- ARM64 Debug 与 Release 构建、46 项 JVM 测试及登录身份 CTest 通过。真实 SQLite 恢复 4,103 条加密记录并继续应用第 4,104 条。Debug Lint 为 0 错误、25 个警告。已核对签名、16 KiB 对齐、50 个 JNI 导出和五种语言资源。未测试手机 Keystore、实际收信及公网部署。

### 12 月 24 日 MySQL 私聊

- Rust 工作区 Release 与服务端 Debug 构建成功，44 项测试和 Clippy（警告视为错误）通过。两个存储模式下均验证了 Windows 启动脚本、双向文本及三种附件传输。使用合成数据，本轮未验证媒体解码、真机或生产负载。
- 本机 MySQL 8.4.13 空库迁移成功。并发重发、异文冲突、强制重启、离线分页、上传跨重启续传、附件逐字节恢复与越权拒绝通过。[回归脚本](../tools/check_mysql.py) 的 `--bulk` 模式用 4 条连接追加 4,100 条消息并重试 68 次，重启后共恢复 4,103 条，双方各有完整副本。
- 另在一次性测试库临时让第二份副本违反约束，验证整笔发送回滚且没有推送，解除约束后重试从消息号 1 开始。缺少连接配置、附件目录参数或已发布文件时均拒绝启动。

### 12 月 24 日 Android

最终单头像版 ARM64 Debug 与 Release 已编译。27 项 JVM 测试通过，包括 6 项地址生效与撤销测试。Debug Lint 为 0 错误、25 个警告。已核对两个 APK 的签名、16 KiB 对齐、29 个 JNI 导出及单头像过渡类。5 种语言的资源和文档链接检查通过。

此前双元素版在 PJX110 上实测了点按头像与三点按钮进入资料页、系统返回与顶部栏返回、动画中快速返回。应用户要求去掉昵称共享动画。14:42 已将单头像版 Debug 保留数据覆盖安装至 PJX110，核对了手机上 base.apk 的 SHA-256 和首次安装时间。用户随后反馈整体正常，未逐项确认保存弹窗与实际退出。录屏命令等待系统硬件服务超时，已关闭本机接收进程，手机拒绝终止等待中的进程。过渡检查使用单帧截图。

### 上一阶段调试入口和键盘

ARM64 Debug 和 Release 编译成功，21 项 JVM 测试通过，含 7 项连点回归测试。两个 APK 的 v2 签名、16 KiB 对齐和 29 个 JNI 导出检查通过。已保留数据覆盖安装 Debug 到 USB 手机 PJX110，冷启动 442 ms，进入会话列表。Debug Lint 为 0 错误、25 个警告。五套语言资源键、占位符和文档链接检查通过。Release 未安装。

PJX110 实测侧栏连点 4 次、超时后再点 1 次不触发，快速连点 5 次弹出密码框和键盘。无取消按钮，返回键可收起键盘，再次返回和点击外部都不会关闭弹窗。已核对不足六位禁用验证、错误重试自动弹键盘、切后台清空输入、正确密码进入调试页。密码输入中让应用退到后台，结束后台进程后恢复原任务，已确认新进程重新弹出空密码框和数字键盘，必须重新验证。测试结束已回到原账号的会话列表。

已登录状态下直接点按手机数字键盘输入 IPv4（含三个点号），「下一项」切到端口。通过临时 USB 端口转发访问本机回环地址上的非演示 TLS 服务，先验证连接成功，再关闭服务验证网络错误。两次测试后连接配置文件的摘要均与原值相同，重新进入调试页恢复原地址和端口。临时服务和转发均已移除。该机通过 ADB 模拟普通句点时会漏点，自动化复测可使用数字小键盘的点号键。

### 上一阶段聊天与工程调整

已构建 ARM64 Debug 和 Release。18 项 Android JVM 测试、3 项宿主 CTest、五种语言资源检查及表情包校验通过。Debug Lint 为 0 错误、25 个警告，清单无警告。已核对两个 APK 的签名、16 KiB 对齐、29 个 JNI 导出、App 注册、语言配置及新旧系统备份规则。真机只安装 Debug，未实测旧系统、备份恢复和真实群服务。

PJX110 实测三点打开私聊对象资料、轻点录音与视频双向切换、数字输入后回车换行、表情分类与选中、插入和整字退格。初始输入框 40 dp，键盘有效高度 908 px，多行输入时切换前后底边差 0 px。覆盖安装后首次打开面板复用 908 px。后台终止进程后恢复原任务，资料页依次返回聊天和会话列表。测试草稿已清空，未录制、未发送。多行推送与历史回读由本机回环验证。

Rust x64 Release 工作区编译、41 项测试、Clippy 和格式检查通过。源码及解压包的两个 Windows 启动脚本通过本机回环联调。使用 `Client_Windows/tests/check_media.py --transport-only` 检查三类附件的分块续传、幂等、顺序推送、CLI 保存和防覆盖。使用不透明字节，不验证解码和播放。协议静态检查覆盖 126 个消息、13 个枚举和 41 对 RPC。Android C++ 编解码器宿主机 CTest 通过，使用真实 Protobuf 库并对齐双方 Ping 字节。

### 上一版调试入口

Android ARM64 Debug 与 Release 编译通过，已核对两个 APK 的 v2 签名、16 KiB 对齐、29 个 JNI 导出、调试入口、校验数据和表情资源。连点计数的 4 项 JVM 测试通过。Windows 宿主使用实际 Java、JNI 和 C++ 校验代码通过 9 项输入测试，覆盖正确、错误、空输入、长度异常、附加和内嵌空字节以及非数字。宿主的可选密码 CTest 同样通过。

PJX110 保留数据覆盖安装 Debug，冷启动 588 ms，直接进入会话列表。该版本的旧入口已被本轮交互替换。用本机非演示模式服务端验证 TLS、Hello、Ping，手机显示连接成功，随后已关闭临时服务。调试页退后台后结束进程再启动，恢复会话列表，未自动恢复调试权限。未在手机上测试 Release 或登录页编辑流程。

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
