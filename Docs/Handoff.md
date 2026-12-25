# 涟音 Ripple · 开发交接

**更新于 2026-12-25 12:01 · PJX110 已覆盖安装群聊 Release，云端演示和邮箱服务均已升级。** 分支 `dev`。换机先拉取分支并按下文恢复原生依赖。

- **本轮功能。** 主页加号按 Reader 展开「添加联系人」「群聊」，搜索和返回可收起。主列表按实际会话恢复头像双向共享转场。[群聊](Groups.md) 支持创建开放群、复制群号、按号加入、会话列表、文字收发、历史、成员、静音、退出和解散。[邮箱账号](Email.md) 支持按 ID 申请、审批、查看联系人，好友间私聊尚未接入。演示和邮箱账号按服务隔离。
- **本机验证。** Android 签名 Release 及 78 项宿主单测通过。R8 重命名 344 个类，60 个 JNI 导出、4 个构造函数、6 个回调、签名及 16 KB 对齐通过。APK 和映射已校验归档到 `dist/Ripple-20261225-1149-Android-arm64-release` 前缀。C++ 3 组、Rust 服务端含隔离 MySQL 8.4 的 45 项及协议 12 项测试通过，Clippy 无警告。
- **本机联调。** [双端 TLS](../tools/check_groups.py) 使用两个 Android 协议客户端验证通知、重试、双向收发与进程重启，47 条测试消息中按成员期分两页读回 45 条。另用本机邮件替身验证两人注册、联系人申请审批与群内收发。未对外发信。尚未真机检查加号展开、头像转场、切群与输入。
- **装机。** 已比对 PJX110 的旧包、签名及本次 11:49 的 Release。ADB 覆盖安装 0.1.0 成功，应用 ID 和首次安装时间不变，设备 APK 的 SHA-256 与归档一致。未卸载或启动应用。
- **云端。** Linux x86-64 Release 通过 44 项服务端和 12 项协议测试，另有 2 项依赖隔离库的测试在 Linux 跳过。备份旧程序、数据库及演示附件后，两库均应用 [0006](../Server/migrations/mysql/0006_groups.sql)，仅邮箱库应用 [0007](../Server/migrations/mysql/0007_email_contacts.sql)。新表和授权、原消息及会话等数量、运行程序哈希、两端口 TLS 1.3、Hello、Ping 与未登录访问拦截通过。未更改系统服务配置或防火墙，未申请真实邮件。详见[部署与回滚](HostedDemo.md#服务和维护)。
- **下一步。** 真机检查会话恢复和头像转场，用同一服务的两个账号验证「+ → 群聊」、按号加入、双向收发和重连历史。线上未做登录或写消息测试。群媒体、回执、未读、入群审批和 Windows CLI 群命令不在首版范围。

- **气泡阴影。** [ChatMessageAdapter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatMessageAdapter.kt) 将消息行上下各 6 dp 内边距移为气泡外边距，给阴影留出绘制空间。Kotlin 语法和差异检查通过，静态核对 17 档屏幕密度下有无日期分隔的行高均保持不变。已随本轮 Release 编译，待真机核对收发两侧的阴影。
- **[Android 聊天](Android.md)。** 主会话列表恢复头像共享转场，侧栏本人资料仍为普通转场，联系人和私聊资料入口保留原动效。图片和圆形视频封面从气泡展开，关闭时按消息 ID 寻找原位置。大图支持双指缩放和拖动。长按正文可选中部分文字，选区菜单提供整条消息删除确认。
- **顶栏点击反馈。** [Actionbar](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/Actionbar.kt) 导航、右侧操作和搜索清除按钮统一使用 24 dp 图标、四周各 8 dp 留白和直径 40 dp 的圆形波纹，触控区域保留 48 dp。已静态核对 5 个图标和 17 档屏幕密度的尺寸计算。待真机检查靠边按压和长按效果。
- **[云端演示](HostedDemo.md)。** 仅演示服务启用 `--demo --demo-direct`，保留原连接挑战、75 秒有效期、3 次尝试和 5 秒冷却。公开测试账号只用合成数据。
- **此前演示登录验证。** 云端通过 Windows CLI 协议验证两账号登录退出，通过 Android 协议确认两账号申请成功。用户已实测固定码登录成功。
- **[Android 界面](Android.md)。** 已按设计调整两步登录、会话列表、私聊输入和消息、个人资料、侧栏及主题。状态栏和 56 dp 顶栏同层，抽屉在下方，三横与返回箭头随抽屉进度联动。侧栏打开联系人列表，主页加号提供添加联系人与群聊入口。所有列表改用 RecyclerListView，空态依据页面显示图标和提示。邮箱账号可按 ID 添加联系人。
- **交互。** 侧栏进入和返回本人资料使用普通页面的 220 ms 渐变与水平平移。头像和相机随页面显示，返回时侧栏保持关闭。聊天页去掉右上角三点，点头像进入资料。连接中直接替换标题。10 项开源许可改为应用内阅读。尺寸统一用 `dpi` 和 `dpf`。详见 [Android](Android.md)。
- **[邮箱登录](Email.md#android-真机联调)。** 全新安装预选 Alice。登录页选择邮箱时，内置服务从 7443 切到 7444，分别校验独立 CA。手动配置保留。已登录用户须先自行退出。确认公网 TLS 1.3、Hello、Ping 和实际发信，用户确认收齐三封邮件。真机邮箱注册、再次登录及恢复仍待验证。邮箱账号好友间私聊尚未接入。
- **[公网服务](Email.md#公网监听与停用)。** 腾讯云已放行全部 IPv4 来源的 TCP 7444，`ripple-email` 已运行，未启用开机自启。独立的 `ripple-demo` 仍在 7443 运行。发信脚本已部署[累计上限](Email.md#累计发送上限)，所有收件人共用 100 次，失败也计数。启用后的公网测试占 1 次，前两封在启用前发送。23:00 复核累计已用 3 次，演示部署未申请真实邮件。实时用量以服务器计数文件为准，升级时保留。不要记录凭据、验证码或请求正文。
- 个人电脑 12 月 23 日的 Windows CLI 缺少 `supports_message_events`，探测当前演示服务会返回错误码 2。使用配套新版 CLI 再执行 `launch_client_remote.cmd probe`。旧 CLI 已用 APK 配套邮箱 CA 通过 7444 探测。勿放宽演示服务的能力校验。

**此前公司电脑发布。** [云端演示服务](HostedDemo.md)已升级，PJX110 已安装新版 Release 并登录 Alice。开发分支为 `dev`，应用和服务端发布基线为 `e3c24ef`，安装包和 R8 映射仅保存在当时的构建机。

- **换机第一步**　拉取 `dev` 后，从仓库根目录执行 `powershell.exe -NoProfile -File .\Client_Android\tools\restore_native_deps.ps1`，再用 Android Studio 打开 `Client_Android`。[依赖包和恢复说明](../Client_Android/lib_core/README.md#原生依赖快速恢复)已随仓库提供，适用于 Windows x64 主机和 Android ARM64 目标。
- 工程使用 AGP `9.3.3` 和 Gradle `9.5.0`。若 IDE 提示最高支持 AGP `9.2.1`，按[官方兼容表](https://developer.android.com/build/releases/about-agp)升级 Android Studio。个人电脑已在原目录安装 Rabbit 3 Patch 1（2026.2.3.7），已核对快捷方式和运行版本，`Client_Android` 已通过 Gradle 同步。

- [消息与同步](Synchronization.md) 已在双账号演示中实现。长按消息可删除本人服务器副本，发送者还可选双方撤回。按可见消息逐条上报已读，聊天页显示单勾和双勾，会话列表显示未读数。旧客户端不能消费新事件，需同步换新。
- [Android](Android.md) 和 [Windows CLI](Connection.md) 均可编辑本人昵称、上传或移除头像。CLI 新增会话、联系人、资料、消息操作和媒体收发。CLI 仍只支持双账号私聊。Android 主界面保持单行标题，断网提示可展开和收起，调试密码框已恢复取消按钮。
- [腾讯云](HostedDemo.md) 演示服务已应用 MySQL 0004、0005，原有 8 条消息保留，原网站、魔塔、共享 MySQL 运行正常。演示数据在服务端未加密落盘，只供受邀测试。
- 此前公司电脑按用户确认清除手机旧 Debug 数据，全新安装工程公开测试签名的 R8 Release。已实测冷启动、云端登录及主列表。未在真机点进会话、发送消息、更改资料或验证删除。未操作电子秤。
- Android 离线删除任务保存在加密缓存，未提交的已读和资料更新仅在内存中。无可见副本的消息清除正文，已发布的附件仍需另做无引用文件回收。服务端未做千人在线压测。

<details>
<summary>已有功能与工程约定</summary>

- `VirtualActivity`、`BaseActivity<P>` 和 `BaseSettingsActivity<P>` 均为空构造。具体页面通过 `route`、`presenter`、`titleRes` 提供页面配置，业务参数仍由具体页面接收。
- [聊天页](Android.md#聊天输入与附件) 通过头像进入资料页，已支持回车换行、录制图标动画、无边框波纹、按键盘高度切换表情面板。群聊已接入群资料页。
- [App](../Client_Android/app/src/main/java/com/roy/android/ripple/App.kt) 统一加载原生库。AndroidX 处理返回，Gradle 生成五种语言配置，备份仅纳入外观偏好。尺寸换算移到 [utils/Dimensions.kt](../Client_Android/app/src/main/java/com/roy/android/ripple/utils/Dimensions.kt)。
- `ActivityLayout` 使用 `activities`、`Entry.activity`、`currentActivity` 和 `onActivityChanged`，设置类基类改为 `BaseSettingsActivity`。[RippleRoutes](../Client_Android/app/src/main/java/com/roy/android/ripple/RippleRoutes.kt) 统一标识和 ID 解析，常量使用对齐的英文注释。`routes` 保留为重建虚拟 Activity 栈的标识序列。已按用户要求将当前调试密码写入 `DebugActivity.kt` 的源码注释，分享源码时可见，运行时仍由 C++ 验证。
- [服务端模块入口](../Server/README.md) 已按接入、网关、会话、推送、业务、仓库和文件存储分开。Rust 共用 [codec](../Protocol/rust/src/codec.rs) 和 [frame](../Protocol/rust/src/frame.rs)，Android [codec.h](../Client_Android/lib_core/src/main/cpp/transport/codec.h) 与 [codec.cpp](../Client_Android/lib_core/src/main/cpp/transport/codec.cpp) 已抽出。协议版本仍为 v1，能力标记见 [Protocol.md](Protocol.md)。
- [DebugActivity](Android.md#调试入口与会话边界) 已接管服务器设置。Debug 和 Release 均在登录页或侧栏底部的版本号上 1.2 秒内连点 5 次，输入独立的六位调试密码，由 C++ 加盐派生后校验。弹窗自动调起数字键盘，可点「取消」终止校验并关闭。返回键和点击外部均不关闭弹窗。切到后台清空输入，回到原入口重新验证。已登录时允许临时编辑 IP 和端口，使用当前 CA 和临时设备 UUID 测试连接，「测试连接」不写配置。「保存」在未登录时立即生效，已登录时保存的新地址会弹出「稍后」「退出」。稍后继续使用当前连接，退出登录后才启用新地址。更换 CA 仍需先退出登录。
- 侧栏头像和聊天栏头像分别打开本人和对方的 [ProfileActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/profile/ProfileActivity.kt)。仅私聊入口保留双向头像共享动画，昵称不参与。虚拟页面路径保留用户 ID。
- [聊天页](Android.md) 的回形针只选图。输入为空时轻点右侧按钮切换语音和圆形视频，按住录制、在线松手发送、左滑取消、上滑锁定，锁定后可停止并预览。语音最长 5 分钟，视频最长 60 秒。圆形是显示效果，MP4 可能包含圆外画面。
- 侧栏「关于」打开独立 [AboutActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/AboutActivity.kt)。聊天页点笑脸可输入 [Telegram 内置静态表情](Emoji.md)。表情包已保留上游许可与出处，公开分发前需核对图像使用权。
- 演示服务复用 v1 附件接口，支持 64 KiB 分块、续传、逐块鉴权和 SHA-256 校验。单文件上限 16 MiB，两个账号合计最多 128 MiB。圆形视频沿用 `MessageBody.file` 和 `round.mp4`。两端均可发送，CLI 通过 `/save 消息号 新文件路径` 保存。旧版不支持视频，请同步更新服务端和两端客户端。详见 [联调步骤](Connection.md)。

- [lib_core](../Client_Android/lib_core/README.md) 的桥接文件按 `jni_ripple_core`、`jni_demo_client`、`jni_session_controller` 和 `jni_sqlite` 成对命名。DemoClient 新增发送媒体、下载和取消传输接口。所有构建配置和 ABI 共用 `Client_Android/lib_core/src/main/cpp/pb/` 下的 13 对 Protobuf 源文件和头文件，生成文件由 CMake 管理，Git 忽略。

- 侧栏「退出登录」使用原生确认框。取消、返回和点按弹窗外均保留会话，主页返回键行为未变。侧栏和关于页共用 [LicensesActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/LicensesActivity.kt)，已加入 Telegram 许可入口。
- 本机 Rust Release 已更新。使用根目录的新启动脚本或日期为 20261224 的 Windows 压缩包。旧版解压目录及 ZIP 仅作历史留存。

- 消息由已鉴权的长连接推送，缺失时补拉。演示服务端要求 Hello 声明 `supports_message_events`，客户端版本 `0.1.1` 或 `0.1.2` 开启推送，沿用 v1 协议。Android 原生传输拆为 [事件循环、通道、TLS 连接及 RPC](../Client_Android/lib_core/src/main/cpp/transport/)，原生依赖默认读取 `.local/native-deps/`。
- Android 使用一个全局 Actionbar、三横菜单、DrawerLayout 和独立 [ThemeActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/)。白色为默认主色。主会话列表与聊天页已恢复头像共享转场，联系人入口保留原动效。日夜切换留在同一个窗口，夜晚铺开、白天收拢，侧栏和主题页均采用 Reader 的 DayNightDrawable，详见 [Android 界面](Android.md)。
- 已选定 `dist/Ripple-logo-options.png` 的 05 号方案。Android 启动图标采用紫色渐变、白色气泡和浅紫声波，提供普通、自适应和单色版本。应用内白色主题保持不变。

</details>

| 上次发布构建机上的文件 | 用法 |
| --- | --- |
| `dist/Ripple-20261224-Android-arm64-release.apk` | 已安装到 PJX110，对应 `Client_Android/app/build/outputs/apk/release/app-release.apk`，本机保留 R8 映射 |
| `Client_Android/app/build/outputs/apk/debug/app-debug.apk` | 此前构建机上的旧 Debug 签名不同。本轮起两种构建共用公开测试签名 |
| `dist/Ripple-20261224-Windows-x64.zip` | 已验证解压版本。云端双击 `launch_client_remote.cmd`，本机使用 `launch_server.cmd` 和 `launch_client_local.cmd` |
| `dist/Ripple-20261224-SHA256SUMS.txt` | 此前公司电脑生成的 APK 与 Windows ZIP 的摘要 |
| `dist/Ripple-20261224-Android-deps-Windows-x64.zip` | 仓库中 `Client_Android/third_party/native-deps-windows-x64-arm64.zip` 的本机副本，含 SQLite。旧版 0.1.0 压缩包缺少 SQLite |
| `dist/SHA256SUMS.txt` | 旧版压缩包的 SHA-256 摘要 |

## 新会话从这里开始

1. 读根目录 [AGENTS.md](../AGENTS.md)，核对本页和实际文件。当前用户指令优先。不同电脑上的绝对路径和 SDK 版本可能不同。
2. 确认本轮任务属于协议、服务端、Android 或 Windows CLI。先看下面对应的入口和验收条件，无需重做已确认的选型。
3. 开工前检查已有修改。每次任务有进展时及时更新本页，交付前写清已做、未做、验证范围、风险与下一步。只记录对下一位开发者有用的事实。

本工程自研代码注释统一使用英文，包括 Protobuf、SQL、脚本和行尾注释。文档用中文，界面按语言资源提供。文本为 UTF-8 无 BOM。用户未明确要求时不编译、不隐式触发编译、不提交 Git。

## 项目与边界

涟音是一个可自建服务的即时通信应用。首批客户端是原生 Android 和 Windows 命令行。服务端使用 Rust。Windows 桌面 GUI、iOS、macOS、Linux 和 Web 仅为预留目录，除非用户明确点名，否则不创建对应工程。

**2026-12-24 架构决策**　已在 [项目约定](../AGENTS.md) 中确认未来客户端共用 Rust IM 核心，各平台保留原生 UI。尚未启动共享核心开发或迁移，当前继续维护 Android C++17 `lib_core` 和现有 Rust Windows CLI，等待用户明确启动。

**最重要的需求变更**　服务器保存消息、附件、回执和同步事件。已经取消一小时投递期限、纯转发服务器、仅由原设备恢复历史三项旧设想。即使双方从未同时在线、旧手机损坏，新设备登录后仍应获取账号有权查看的全部未删除历史。

- 邮箱验证码登录已提前。首次验证自动注册。一个账号可同时登录一台 Android 和一台 Windows CLI，新登录替换同平台旧会话。
- **静默登录是强制要求。** 已登录用户重启后直接进会话列表，禁止闪过登录页。后台先 `ResumeSession`，凭证明确被拒后才 `RefreshSession`。除从未登录外，仅用户主动退出，或服务端在刷新重试后仍明确拒绝鉴权，才进入登录页。断网、超时、TLS 失败和服务异常均保留主界面并重试。
- 扫码或手动添加联系人，接受申请后才能私聊和通话。群聊支持开放加入、申请审核、退出、解散及个人免打扰。仅可读取有效在群期间的消息。
- 消息包括文本、图片、语音、文件、系统事件和通话记录。Unicode 表情属于文本，@ 提及位置按 UTF-8 字节计。首版通话限一对一，使用 FFmpeg 和 Google WebRTC。
- 服务器落库算已发送，任一接收设备落库算已送达，实际看到某条消息才算已读。群消息仅作者能查该条消息的已读人数和名单。同步进度不能代替已读回执。
- 默认删除本账号全部设备上的副本，作者可额外选择为双方撤回。离线端下次联网收敛。已删除内容不得从历史、事件重放或附件入口重新取回。
- 传输使用 TCP、TLS 1.3、AES-256-GCM、自研 RPC 与 Protobuf。4 字节大端长度只计算正文。服务端可以处理明文，尚未设计端到端加密。

## 当前工作区

| 方向 | 已经写入 | 仍需实现 |
| --- | --- | --- |
| 协议 | [13 份契约](../Protocol/ripple/v1/)，[Frame 与 41 对 RPC](../Protocol/ripple/v1/frame.proto)，[静态检查](../Protocol/tests/check_protocol.py)，[Rust 共享帧和 TLS](../Protocol/rust/src/lib.rs)，Android 与 Rust 已通过 Hello 和 Ping 联调 | 正式业务 RPC 联调 |
| 服务端 | [Tokio 服务入口](../Server/src/main.rs)、[网关与分派](../Server/src/gateway/gateway.rs)、[双账号演示](../Server/src/demo.rs)、[MySQL 迁移](../Server/migrations/mysql/)、[持久化回归](../tools/check_mysql.py)、[邮箱登录](../Server/src/service/email_auth.rs)、[持久会话](../Server/src/session/durable.rs) | 云端实际投递、真实用户私聊、无引用媒体回收与服务端存储加密 |
| Android | `app`、`lib_ktv`、`lib_common`、`lib_core` 四个模块，[调试页](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/debug/DebugActivity.kt)、[C++ 探测](../Client_Android/lib_core/src/main/cpp/transport/probe.cpp)、[静默登录控制器](../Client_Android/lib_core/src/main/cpp/session/session_controller.cpp)、[演示私聊与媒体](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/)、邮箱登录与加密消息缓存 | 真机登录与冷启动验证、真实用户私聊、附件本地持久化 |
| Windows CLI | [Rust 命令行入口](../Client_Windows/src/main.rs)、[probe](../Client_Windows/src/probe.rs)、[demo](../Client_Windows/src/demo.rs) 支持会话和联系人导航、个人资料、删除、回执、收发和保存附件，[login](../Client_Windows/src/login.rs) 可核验邮箱登录 | 真实用户聊天、静默恢复、持久化和同步 |

### 开发时查哪里

- [架构和联调顺序](Architecture.md) · [RPC 与帧格式](Protocol.md) · [消息和通话](Message.md) · [同步与删除](Synchronization.md)
- [登录、凭证和加密](Security.md) · [数据库事务边界](Database.md) · [Android 交互与参考代码](Android.md)
- Android 包名已确认 **`com.roy.android.ripple`**，最低 API 24。以 [Reader](https://github.com/iqosjay/Reader) 为准，使用 Material Design 2、VirtualActivity、MVP、纯 Kotlin 布局。主题、揭露动画、搜索及纵向 FAB 直接复用 Reader 的实现。扫码按 [MFA](https://github.com/iqosjay/MFA) 的 CameraX + ZXing。聊天布局与表情参考 Telegram，Material Design 2 优先。
- Android 的 `lib_core` 使用 C++17、非阻塞 TCP、epoll ET，所有原生依赖最终并入 `libripple.so`。SQLite 使用官方源码与 Reader 封装，AES-256-GCM 加密敏感字段。登录页进入调试页后可输入 IP 和端口，局域网调试无需 USB 转发。
- 仅参考 [nexus-proto](https://github.com/pinealctx/nexus-proto) 设计，保留 [README 致谢](../README.md)。不要复制该仓库代码、引入 gRPC 或改为会话级已读。私聊 ID 的高 32 位是较大用户 ID，低 32 位是较小用户 ID。

## 建议的下一个可验收步骤

1. 先在获授权的手机上核对新版两步登录、抽屉拖动与主题切换、头像转场、联系人、搜索及空列表，检查键盘和表情切换、长消息与录制。再对照 Windows Bob 验证已读、未读、删除、撤回、头像和昵称，确认后再操作测试数据。检查主界面连接标题、搜索返回、断网和快速重连时的列表位移，覆盖多行提示和切页场景。复测调试弹窗。核对空输入、输入一半、校验中点击「取消」以及取消后切入后台再恢复，均不应进入调试页或自动重弹。
2. 参照 [Android 真机联调](Email.md#android-真机联调) 由用户从手机自行申请新邮件并完成验证。核对端口、首次注册、再次登录账号一致性、Keystore、冷启动恢复、断网重试、同平台替换及主动退出。本轮已授权的投递均已完成。
3. 复测调试页地址切换、资料编辑后手动展开侧栏、快速返回、旋转恢复、离线许可阅读、录制、取消、预览和续传。仅操作指定手机，禁止操作公司电子秤。
4. 接入真实账号私聊、移除联系人与群审批，验证多设备离线补拉、逐条跳读、本账号删除及存储加密。群媒体、群已读、附件容量扩展及通话仍待开发。

## 检查记录

### 12 月 25 日 云端演示登录和 Android 界面

- 已在原云端用 Android 协议复现两个账号申请均返回服务不可用。仅重启演示服务并启用固定码直接验证。Linux Release 40 项测试通过，保留禁用直接登录时的人工投递检查。正式邮箱服务进程未改变，未发信。用户确认现有手机端固定码登录成功。Windows 远程启动脚本已去掉等待 SSH 的提示，`launch_client_remote.cmd probe` 验证通过。
- Android 执行 `:app:assembleRelease`、`:app:testDebugUnitTest` 和 `:app:lintDebug`，指定本机 SQLite JNI 桥后 69 项单元测试全部通过，无跳过。已有宿主登录身份检查通过。R8 已启用，APK 签名校验通过。Lint 0 个错误、31 条警告，主要是 KTX、依赖版本、平台兼容和资源建议。核对五种语言的相关资源，未操作设备，未验证新 UI 的运行效果。

### 12 月 24 日晚 云端演示升级

- 个人电脑用 Rust 1.96、Zig 0.14.1、protoc 37.1 和锁定依赖交叉编译 `ripple-server` 的 `x86_64-unknown-linux-musl` Release 及测试程序。在 Ubuntu 上运行 39 项服务端测试，全部通过。候选程序在独立回环端口使用临时内存数据验证两个账号登录、错误重试和跨连接拒绝，未连接生产库。
- 仅替换演示二进制和接收脚本，备份与回滚位置见[维护说明](HostedDemo.md#服务和维护)。校验上传及运行中程序的 SHA-256，复核 systemd 状态。未更改防火墙、数据库结构、配置、媒体或密钥。只重启 `ripple-demo`，保留开机自启。邮箱进程未重启。
- 7443 公网 TLS 1.3、Hello、消息事件、资料能力及 Ping 通过。无人接收时两个演示账号均按预期拒绝发码。通过服务器本机连接与已安装的接收脚本分别验证两账号的挑战和共用测试码，断开后无残留接收套接字。未在上线实例登录、替换用户会话或发送消息。7444 再次通过公网 TLS、Hello 和 Ping。未重编 Windows CLI 或 Android。

### 12 月 24 日晚 Android 与邮件投递

- `:app:assembleRelease` 成功，核实 APK v2 签名、16 KiB 对齐、两份公开 CA 与 ARM64 ABI。通过 `adb install -r` 覆盖安装并核实手机 APK 的 SHA-256 与本机一致（`72d91df10f701ca33daab2f63fa9ddc8a312e1e3fe62dd399e78b754fea2766c`）。首次安装时间不变，无 DEBUGGABLE 或 TEST_ONLY 标志。冷启动和侧栏资料往返实测通过。用户确认返回动效。
- AGP 默认未注册 Release 单测任务。本轮用临时 Gradle 初始化脚本为 Release 变体设置 `builder.hostTests["UnitTest"].enable = true`，执行 `:app:testReleaseUnitTest`。68 项中 58 项通过、无失败，含登录切换、证书选择、自定义地址、[许可路由](../Client_Android/app/src/test/java/com/roy/android/ripple/modules/about/LicenseNoticeTest.kt) 和 [连接状态](../Client_Android/app/src/test/java/com/roy/android/ripple/modules/chat/ChatNoticeTest.kt)。10 项 ChatHistory 测试缺少宿主 SQLite JNI 库而跳过，补齐 [RIPPLE_TEST_SQLITE_LIBRARY](../Client_Android/lib_core/README.md) 后重跑。
- 静态检查五套语言、10 个许可条目及对应离线正文。暂存文件均为 UTF-8 无 BOM，文档本地链接已核对。`git diff --cached --check` 仅提示 `assets/licenses/apache.txt` 末尾空行，已逐字节核对该文件与 Abseil 20250814.1 的 LICENSE 一致，保留上游原文。两份内置证书分别限定在对应 IP 和端口。手机可连接 7444 的 TCP 端口，未从手机申请新邮件或验证邮箱登录。
- Windows 和 Ubuntu 各通过 [9 项发信离线测试](../Server/mail/test_send_code.py)。模拟 140 次并发申请，仅 100 次获得发送额度。线上脚本通过离线检查，公网实际投递后已用次数从 0 变为 1。systemd 仅重启邮箱服务，演示进程未变。服务重启、故障处理及用量核对见 [Email.md](Email.md)。

### 12 月 24 日 Windows 换机

- 在独立目录使用 Windows PowerShell 验证全新解压和二次补齐，共 5415 个文件。移除测试目录中的 SQLite 头文件并修改示例文件后重跑，头文件恢复，示例文件未被覆盖。宿主工具输出 `libprotoc 37.1`。本次只验证依赖恢复，未执行编译或真机操作。

### 12 月 24 日 消息事件、资料与 R8 发布

- 重新部署专用服务后，远程启动器的 TLS、Hello、Ping 以及消息事件和资料能力均通过。PJX110 上安装包 SHA-256 与本机一致，系统标志不含 DEBUGGABLE 或 TEST_ONLY，真实登录后可见对方会话。独立 Windows 包解压后已验证本地双账号联调和公网探测。
- Android Debug 单元测试 62 项、主机 C++ 3 项全通过。Release 经 R8 混淆 269 个应用类，检查 57 对 JNI 方法与导出、4 个构造函数、签名 v2、16 KiB 对齐、表情包和 CA。APK 对应映射单独归档于 `.local/r8/3369f40fa0d5727a/mapping.txt`。
- Windows Rust Release 工作区 59 项测试、Linux 服务端 37 项测试、Clippy 和格式检查通过。协议检查通过。Windows 伪终端验证会话切换、逐条已读、上传头像、改昵称、发图、撤回和单方删除保留对方副本。另有图片、音频、视频传输测试，未验证音视频解码。
- 隔离 MySQL 8.4 验证重启恢复、4 个并发写入端新增 4100 条消息及 68 次重试、回执、撤回、附件与头像鉴权、资料更新去重。使用云端同等权限另跑一遍会话及变更验证通过。本地模拟邮箱登录、替换会话通过。未发送真实邮件。

### 12 月 24 日 主界面标题及网络提示

- 静态核对五套语言资源、聊天文案参数、主界面和预览标题，以及两个 VirtualActivity 停止时结束动画的路径。旧副标题资源和引用已移除。后续构建已通过，未验证真机动画。

### 12 月 24 日 CLI 启动入口

- 使用现有 Windows Release 程序运行 `tools/check_demo.py`，本地服务端与客户端启动、探测、验证码重试、双账号登录、双向 Unicode 收发和退出通过。同步更新附件测试脚本的入口名。
- 远程脚本在本地地址、端口和 CA 变量冲突时仍通过公网 TLS、Hello、Ping。已验证交互选 Bob、参数指定 Alice、等待管理员接收、无效账号拒绝和缺少 CA 拒绝。单独复制到含空格的临时目录时，使用 `tools/demo_ca.crt` 也通过远程探测。本次未申请远程验证码、未重新编译、未操作手机。

### 12 月 24 日 公网直连与密码框调整

- 放行后 Windows CLI 使用内置同源 CA 直连验证 TLS 1.3、Hello 和 Ping。单次连接 47 ms、Ping 4.03 ms。手机 Alice 和 Windows Bob 使用一次性验证码登录，手机界面确认收到 Windows 发出的测试消息。手机输入法转换了模拟按键，未按原样验证指定英文回包。CLI 再次登录确认双方各一条消息，双方各有两份消息副本，未核实反向实时延迟。
- [DebugAccess](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/debug/DebugAccess.kt) 使用系统本地化取消文案，沿用宿主请求取消和清理逻辑。静态核对了入口、外部点击、验证任务与失效回调。未编译本次弹窗改动。

### 12 月 24 日 Linux 部署与 Android 全新安装

- Linux x86-64 Release 在本机 WSL 构建，29 项服务端测试和 Clippy 通过。校验上传文件摘要与 systemd 单元，核实独立账户、表授权和运行目录权限。服务器回环验证无接收者拒绝、交互式终端取码、登录、同步、重启恢复、退出和拒绝旧凭证。未发送真实消息。测试结束后会话和消息表均为空。
- Android ARM64 Debug 与 Release 构建通过，51 项 JVM 测试通过，Lint 为 0 错误、25 个警告。签名、16 KiB 对齐、50 个 JNI 导出、五种语言和包内 CA 均已核对。PJX110 确认全新安装、冷启动和预设地址。未操作其他设备。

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

PJX110 实测侧栏连点 4 次、超时后再点 1 次不触发，快速连点 5 次弹出密码框和键盘。当时版本无取消按钮，返回键可收起键盘，再次返回和点击外部都不会关闭弹窗。已核对不足六位禁用验证、错误重试自动弹键盘、切后台清空输入、正确密码进入调试页。密码输入中让应用退到后台，结束后台进程后恢复原任务，已确认新进程重新弹出空密码框和数字键盘，必须重新验证。测试结束已回到原账号的会话列表。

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

`.local/`、`dist/`、`target/` 和 Gradle 构建产物均不随 Git 同步。iOS、Linux、macOS、Web 四个预留目录仅放 `.gitkeep`。新电脑首次运行服务端会生成独立 CA，客户端需重新导入。Android Debug 和 Release 按项目所有者要求使用 Reader 已公开的 `roy_pub.jks` 及其公开 Gradle 配置，任何人均可使用该身份签名。不得将其用于服务端 TLS 或证明发布者身份。私人环境、验证码、会话凭证及本地 TLS 私钥均不入库。
