# 涟音 Ripple · 开发交接

## 2026-12-27 · 个签、邮箱找人、头像转场和官网

- 个签归入公开资料，联系人副标题改用个签。空值由各端本地化展示，不写入资料。ID 与完整邮箱共用精确查找，个人码默认 ID，主动切换到邮箱码时提示隐私。无需清空账号。
- 已接通服务端、共享核心、Android、Windows 桌面和 CLI。隔离 MySQL + TLS 下的 `tools/check_email.py --social-only`、`tools/check_desktop.py` 通过，覆盖非好友精确查找、签名保存与清空、多端同步和每账号 60 秒 30 次的共用限额。未使用真实邮箱。
- Android 176 项单测及四架构 Release 构建通过，67 项 JNI、R8、16 KiB 对齐及宿主 JVM 资料投影通过。已加入群聊到群详情、群成员和联系人到个人资料的头像共享动画，三个新入口均普通返回。18:37 PJX110 覆盖安装成功，首次安装时间不变，实机 APK 摘要与官网一致。Windows 桌面测试通过 41 项，CLI 16 项。工作区 Clippy 通过。
- 18:16 [正式服务](Deployment.md) 已部署，保留账号、附件和数据库。18:38 更新 [Roy 空间](https://www.stupidxp.icu/) 和 [涟音官网](https://www.stupidxp.icu/ripple)。两个页面通过九种屏宽检查，十个静态文件和三个安装包经公网回读比对通过。下载来自 `Builds/`，详见[发布说明](Website.md)。
- 待真机体验三处头像转场，重点看滚动后点按、快速返回及查看自己资料时的相机徽标。未代操作用户账号验证线上个签、邮箱码或好友申请。

## 2026-12-27 · Android 来电、语言切换、缓存动效与页面参数

- **接听崩溃**　PJX110 的 Release 在 WebRTC 首次加载时因 JNI 找不到 `org.jni_zero.JniZero` 而中止。R8 只保留该类和 `init()` 的原名及签名。[发布检查](../Client_Android/tools/check_release.py) 对旧包会明确报错，修复包通过。直接调用正式 APK 的测试端完成了语音应答协商、静音和双向合成视频解码，测试端已卸载。
- **交互**　[Android 来电](Calls.md#android-来电操作) 改为上滑 56 dp 松手确认，支持回退和取消。已排查 [20 个虚拟页面和 8 个列表适配器](Android.md#界面与交互约定)，页面标识和必要依赖留在构造函数，可选事件使用可空属性。保留 AppCompatActivity。
- **回归**　16:56 包在 PJX110 上验证了侧栏、个人资料、联系人、语言、缓存、表情面板和 Ripple Bot 资料页往返。用户确认 Windows 与 Android 同局域网语音、视频通过。实机验证了滑动、辅助功能激活和 WebRTC 回环，未验证真实 TalkBack 导航。
- **跨网**　用户已放行[中继端口](Calls.md#部署-turn)，手机蜂窝网通话成功。公网 STUN、带认证的 TURN 分配和双向数据均已验证。Windows 强制走公网 TURN，UDP 与 TCP 的语音、视频分别通过。复用凭据连续测试存在偶发失败，见[部署记录](Deployment.md)。
- **来电提醒**　前台语音和视频来电使用系统铃声与来电振动，头像涟漪和上滑提示共用动画。用户确认听到铃声。PJX110 上的[独立测试包](Calls.md#在手机上复现来电)通过重复事件、宿主重建、拒绝、远端取消及接听前停止提醒测试。实测两帧涟漪位置变化、上滑拒绝，临时包已卸载。
- **设置**　先预翻译设置页，返回完成再提交语言。PJX110 首次切换还报告 `screenLayout`，原先会重建宿主。补充处理后，首次从跟随系统切到简体中文的黑帧从 4 减到 0，切回也无黑帧，窗口保持不变。数字与分段条共用的动画从 280 ms 改为 560 ms，已验证中间值及终态，未清理缓存。
- **交付**　17:43 保留数据覆盖安装四架构 [Release](../Builds/Android/Ripple.apk)，手机与发布包的 SHA-256 前缀均为 `165ce9af3b96`。174 项单测、必要 Lint、16 KiB 对齐、66 个 JNI 接口和 WebRTC 入口检查通过。已恢复跟随系统并返回首页，手机只保留正式包。
- **下一步**　核查复用同一凭据连续测试中继时的候选分配，补测通话中途切网和实际 TalkBack 导航。

## 2026-12-27 · Android 外观与语言、Windows 表情

- **Android**　[设置页](Android.md#启动语言和备份) 在返回前用目标语言绑定标题、返回说明和列表。主题揭露补绘软件截图缺少的顶栏阴影。明暗模式保持原横排阈值，勾选用 200 ms 缩放交接。主按钮试用 64 dp 后按反馈恢复 56 dp，加号 24 dp。手指上滑隐藏、下滑显示，可中途反向，保留原菜单。
- **真机**　PJX110 核对语言返回时的繁中、日语、跟随系统，比较明暗模式和海蓝、青绿切换的投影与勾选中间帧。已恢复原偏好。16:24 保留数据覆盖安装该轮四架构 [Release](../Builds/Android/Ripple.apk)，SHA-256 前缀 `84cae8665c8f`。上滑隐藏、下滑显示和再次展开、收起均通过。170 项单测、必要 Lint、16 KiB 对齐与 JNI 检查通过。 该机 `screenrecord` 测试没有输出视频，验证改用局部截图。临时文件已清理，设备上仍有一个休眠的录屏测试进程，系统拒绝结束，未重启用户设备。
- **Windows**　[离线表情](Emoji.md) 直接共用 Android 索引、图片包与握手图层。DirectWrite、原生 RichEdit、分类及变体面板保持 Unicode。全表解码、连续重复表情、输入框组合表情删除与撤销、100% / 150% 渲染验证通过。桌面与核心默认测试共 50 项通过，6 项依赖独立环境的用例跳过。Clippy 和格式检查通过。尚未在真实会话中做跨端收发或五笔输入法验证。
- **分发**　`dev` 已同步该轮源码和 [Windows x64 便携包](../Builds/Windows/RippleDesktop.zip)，产物由 Git LFS 管理。桌面 ZIP 的 SHA-256 前缀为 `b0fc25ccc37b`，已逐项核对程序、README、LICENSE 和含表情来源的第三方声明。已启动独立目录 `target/desktop/release` 下的新版桌面端，EXE 的 SHA-256 前缀为 `5fd343ef0dd1`。Android 后续版本见上方来电修复记录。

## 2026-12-27 · Android ChatActivity 重进定位重做

- **反馈**　此前两次修复在模拟器通过，PJX110 录屏约 7–8 秒重进偏向旧消息、12–14 秒部分可见的末条被吸到底部。15:23 安装的 `a66692c6c0b7` 在手机上复现两处偏移。
- **实现**　[聊天阅读位置](Android.md#聊天阅读位置) 采用反向布局，最新行在位置 0。键盘默认收起，按靠近输入栏的消息 ID 和底边偏移恢复。只有末页最新行的底边已到位才清除书签，部分可见仍记录。旧版顶部偏移失效一次，保持消息、草稿和登录状态。
- **同步**　私聊打开最新页前与首页的末条 ID 对照。加载更早的分页不会消耗新到达的消息版本。回到底部后丢弃迟到的旧页，群聊在已有分页请求时仍能排队取最新页。
- **定位**　真机首次布局正确，异步加载图片后一次临时测量将 1836 px 的列表按 2376 px 重新排版，造成 540 px 漂移。关闭聊天列表的内容自动测量，实际可用高度由父布局与输入栏决定。加载和重试文案在照片占位区内显示，避免行高变化。
- **真机调试**　PJX110 用保留数据的调试包验证，图文及语音附近、末条裁切 168 px、实际底部、顶栏和系统返回均恢复。键盘使列表缩短 908 px，退出时 43 px 裁切量在默认收起和再次弹出时均保持。仅滚动和切换页面，未发送消息。已从源码移除临时位置日志。
- **构建与安装**　168 项 Android 单测通过。四架构 阶段验证包（SHA-256 前缀 `a451be1caf6a`）通过必要 Lint、16 KiB 对齐和 R8 后的 JNI 检查。15:45 已保留数据覆盖安装 PJX110，首次安装时间未变。Debug 也已重新构建，两个包均已确认不含临时诊断标记。
- **Release 复测**　同一私聊在列表底部、部分可见的末行、文字、语音、照片及图片横跨输入栏处退出重进，顶栏或系统返回后同键盘状态下比对的消息区域逐像素一致。键盘打开退出，默认收起后按输入栏对齐，图片区域有少量像素差别，未见位置移动。再打开键盘时比对区域完全一致。暂未在其他机型或群聊真机验证。
- **版本**　定位修复已纳入上方的四架构发布包。

## 同日 · Android 发送定位、首页菜单与 Windows 消息气泡

- **手机**　14:02 已在 PJX110 保留数据覆盖安装 [Android Release](../Builds/Android/Ripple.apk)。手机、构建目录与发布包的 SHA-256 一致，首次安装时间未变。
- **Android**　[首页](Android.md#首页与功能入口) 收起时只保留 56 dp 按钮和 24 dp 加号。展开时从近到远依次出现群聊、联系人、扫一扫，保留遮罩、反向中断和键盘焦点限制。
- **发送定位**　新录屏约 5 秒和 8 秒处，输入法保持展开，新消息显示后列表回到历史。当时在发送确认后继续保持底部，本轮已由 [ChatViewport](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/message/ChatViewport.kt) 与反向布局接管。从历史发送时跳过跨屏移动，文本确认复用原控件。用户拖动时立即解除跟随。旧版模拟器结果不能覆盖本次真机现象。
- **Android 验证**　157 项单测通过，含 [6 项入场与定位测试](../Client_Android/app/src/test/java/com/roy/android/ripple/modules/chat/message/ArrivalTest.kt) 和 [5 项菜单测试](../Client_Android/app/src/test/java/com/roy/android/ripple/modules/main/FloatingMenuMotionTest.kt)。四架构 Release 的 SHA-256 前缀为 `0228bed26149`，已通过 Release 必要 Lint、16 KiB 对齐、66 个 JNI 接口、5 个构造函数和 9 个回调检查。
- **Windows**　[桌面版](../Client_Windows/README.md) 语音在气泡内暂停、继续、拖动和复位，图片及 MP4 显示缩略图。前台可见附件按 64 KiB 逐块让出 RPC 通道。当前会话保留最多 24 张缩略图和 16 MiB 原始媒体，切换会话释放。未改协议。旧进程仍在运行，Cargo 最后一步无法覆盖已占用的入口文件。[桌面便携包](../Builds/Windows/RippleDesktop.zip) 使用同次链接完成的 `target/release/deps/RippleDesktop.exe`，已核对 x64、哈希、说明和许可。
- **桌面验证**　共享核心与桌面 45 个默认测试实例通过，另跑隐藏播放器验证 AAC、Opus、H.264 取帧和播放控制。Clippy 无警告。浅色 100% 和深色 150% 离屏渲染检查了气泡位置、缩略图像素和进度条命中。尚未在实际会话中联调，也未验证扬声器。
- **下一步**　真机复验输入法展开时连续发送、回到底部后退出重进。桌面版待真实消息验证。

## 同日 · 通话修复、Windows 内置媒体与 Android 滚动

- **通话**　已复现 Android WebRTC 150.7871.10 在已启用的音轨上调用 `setEnabled(true)` 返回 false，旧代码在交换 SDP 前就中止。现按目标状态设置并验证，补齐 Android 17 本地网络授权。API 37 模拟器生产媒体引擎主叫和被叫均通过，重复静音及恢复后对端继续收到音频包。Windows 可丢弃失效的单个候选，缺摄像头时保留语音和接收视频。后续真机进展见本页顶部。
- **中继**　[服务器已部署](Deployment.md)，双方接听后各自获得 2 小时临时凭据。受控测试隧道中 Windows 双端强制 TURN 的音频和视频通过。后续公网验证见[部署记录](Deployment.md)。
- **Windows**　[桌面便携包](../Builds/Windows/RippleDesktop.zip) 在程序内显示图片、播放音频和视频。隐藏窗口验证 AAC、Opus、H.264、暂停、拖动和变速。播放使用 WebView2，仅从内存接收媒体，不调用默认播放器。未验证实体扬声器。
- **Android**　顶栏和状态栏由公共容器统一投影，固定 3 dp。发送后按同一消息的本地和确认标识跟随到末尾，用户拖动即解除。API 37 模拟器用实际输入框及模拟回执复现旧版跳动，新版在私聊开关输入法、群聊打开输入法、不同阅读位置、即时和延迟确认共 18 种场景均停到末尾。Android 和 Windows 语音只显示时长秒数。
- **验证**　Android 150 项测试通过，Lint 0 错误、48 警告。四架构 [Release](../Builds/Android/Ripple.apk) 通过 66 个 JNI 接口、5 个构造函数、9 个回调和 16 KiB 对齐检查。Rust 工作区 108 项通过、8 个按需用例，fmt、Clippy 通过。另跑 JNI 桥接、隔离 MySQL 与 TLS 通话流程、WebView2 播放和中继测试。更新了 APK、Windows 桌面包及 [Windows 服务端](../Builds/Windows/ripple-server.exe)。
- **复测**　桌面端已重新启动，用户已完成同局域网和蜂窝网通话测试。

## 同日 · Android 真机更新

- PJX110 已保留数据覆盖安装 `dev` 提交 `4b5b00c` 的 [Release APK](../Builds/Android/Ripple.apk)（0.1.0）。手机上的安装包与发布包 SHA-256 一致。此次仅验证安装，真机功能待试用。

## 2026-12-26 · 私聊通话、联系人备注和输入体验

- **服务器**　23:15 正式 TCP 7444 已升级到[迁移 0014](Deployment.md)，7443 保持关闭。Linux 38 项测试及三个平台公网鉴权边界验证通过。Windows 本地另跑了 28 项服务端单测，隔离 MySQL 验证了两端响铃、先接通者独占、双向信令、拒绝越权和仅本人同步的联系人备注。
- **音视频**　[通话说明](Calls.md)涵盖 Android 前台和 Windows 桌面的好友私聊。两端使用 Google WebRTC，FFmpeg 的音频 DSP 计算本地麦克风电平。该版仅支持网络可直达的端点。中继进展见上文。尚无系统后台来电和持久化通话记录。Windows 的 WebView2 模拟音视频双端测试、Android 无窗口模拟器双端合成视频解码通过，后续跨端实测见本页顶部。
- **联系人**　他人资料页及桌面好友菜单可修改自己的备注。再次编辑清空会恢复原昵称。服务端按联系人关系的两端分别保存，原昵称仍可搜索。
- **Android**　播放语音时进度条原位替换波形。模拟器打开真实输入法时，旧版短列表在播放时上移 168 px，新版从开始到播放结束首行均保持在 159 px，当时顶栏投影高度为 0，现已统一为 3 dp。长列表 45 次采样的滚动位置和顶栏阴影也保持不变。
- **文字草稿**　Android 增加 1.1 秒停输提交，CLI 接入私聊和群聊续写、发送与清空。CLI 的未确认文字仅驻留内存，强制中断可能丢失。
- **验证**　四架构 Release 通过 65 个 JNI 接口、DEX、R8 及 16 KiB 对齐检查。API 37 无窗口模拟器覆盖安装、散列及冷启动通过。145 项 Android 单测通过，Lint 0 错误、48 条警告。Rust 工作区 97 项通过、7 个按需用例，另跑 JVM 回调、桥接、通话媒体、桌面会话、隔离 MySQL 和真实 Release CLI 的草稿同步。Clippy 全工作区通过。草稿测试中的 Android 端由协议客户端模拟。
- **产物**　[Android](../Builds/Android/Ripple.apk) 65.88 MiB，每种 ABI 的自研原生代码仍只有一个 `libripple.so`。WebRTC 和两个 CameraX 原生库独立打包。[桌面便携版](../Builds/Windows/RippleDesktop.zip)、[命令行](../Builds/Windows/ripple-cli.exe)、独立登录程序和 Windows 服务程序已更新。
- **交付与复测**　`dev` 在 `a683b84` 基础上加入通话、备注、草稿同步和语音播放修复，五个发布产物随 Git LFS 分发。真机复测重点为输入法展开时播放语音、与 CLI 双向续写草稿。

## 同日 · Android 原生代码迁移

- **构建**　移除本仓库自研 C++、JNI 转发文件和 Android CMake 目标。Gradle 使用 cargo-ndk 将 Rust `cdylib` 按 ABI 打包，原有 Java 接口不变。SQLite 仍为官方 3.55.0 C 源码，由 `cc` 静态编入同一 `libripple.so`。CameraX 的两个自带库保留。旧 OpenSSL、Protobuf C++ 和 Abseil 离线开发包已由精简的 SQLite 源码与 protoc 工具包取代。见[依赖和测试](../Client_Android/lib_core/README.md)。
- **本地数据**　保留 Reader 风格 Java API、现有数据库结构及加密流程。数据库和语句由所属线程管理。调试入口继续验证原有盐、迭代次数和校验值，使用 ring 校验，不轮换密码。
- **验证**　Windows 上 13 项 Rust 测试、单独的 JVM 回调测试、`-Xcheck:jni` 桥接检查和 17 项聊天历史宿主测试通过。未提供真实调试入口密码文件，未运行该可选用例。Android 131 项测试通过，Lint 无错误、48 条警告。四架构 Release 已通过 58 个 JNI 接口、DEX 和 16 KiB 对齐检查，安装到 API 37 的 16 KiB x86_64 模拟器，安装包散列一致，启动页进入前台。PJX110 已保留数据覆盖安装该迁移版，复核手机和本机 APK 散列一致。

## 同日 · MD3、Rust 通信与 Windows 桌面

- **分支**　GitHub `dev_m2` 已备份 MD2 版 `ee4bf13`，核对远端指针和 LFS 对象。`dev` 的 [Builds](../Builds/) 通过 Git LFS 分发四架构 Android 安装包、桌面便携包和服务端。当时未修改 CLI。
- **Android**　[设计约定与验收](Design.md)和 `AGENTS.md` 已收录四项偏好及原句。标准 MD3 外观页取代旧编辑器，提供五套完整色彩方案、明暗模式和可选壁纸配色。默认取自 Logo 紫，取消任意调色。主页从 840 dp 起列表和详情并排，从 1200 dp 起增加导航栏。侧栏、聊天及多选行为见[会话管理](Dialogs.md)。
- **手机**　PJX110 已从 `193e29a` 的语言名称版 保留数据升级到本地 `dist/Ripple-20261226-eventcenter-Android-release.apk`。安装后设备 APK 与本地文件的 SHA-256 一致。其后已升级至上述 Rust JNI 版。
- **语言切换**　新增 Kotlin [EventCenter](../Client_Android/app/src/main/java/com/roy/android/ripple/base/EventCenter.kt)。事件接口统一为 `subscribe`、`unsubscribe`、`broadcast`，宿主销毁时自动取消订阅。语言偏好变化和系统配置回调由宿主统一处理。有效语言改变时保留宿主、窗口和通信会话，按路由重建虚拟页。只改偏好时刷新选中项和设置摘要。详见 [Android 说明](Android.md#启动语言和备份)。
- **语言验证**　131 项单测通过，Lint 0 错误、48 个警告。API 37 模拟器切换五种语言和跟随系统，未出现宿主重建。已登录真机和旧系统上的语言切换仍待复核。
- **桌面**　[Windows 客户端](../Client_Windows/README.md)使用 Rust、Win32、Direct2D、DirectWrite 与原生输入框。便携包 [RippleDesktop.zip](../Builds/Windows/RippleDesktop.zip) 已核验 x64 可执行文件、许可和依赖声明。界面目前为简体中文，离屏渲染和工作线程联调已通过，真实键鼠、输入法、托盘与通知仍待人工验收。
- **通信**　Android 与 Windows 桌面使用 [Client_Core](../Client_Core/README.md)，CLI 使用独立的 Rust 连接。Android 继续使用原有 Java 接口及本地存储。Windows 工作区 `cargo test --locked --workspace` 报告 67 项通过，另有按需运行的集成测试。fmt、Clippy 和协议检查通过。隔离 MySQL 已验证三端同时在线、桌面续期、登录替换、退出、草稿、机器人、群聊和媒体，桌面加密会话可恢复。
- **服务端**　21:01 曾部署 [0013 桌面会话](Deployment.md)，原 7443 继续关闭。Linux 30 项测试及三种平台标识的公网 TLS 握手和未授权拒绝检查通过。本轮线上检查没有发送真实邮件。重启主机后需确认服务状态，未改变原有手动启动配置。
- **后续**　优先收集手机试用反馈，复核原生桌面输入和窗口行为。下载构建产物时请确保已拉取 Git LFS 对象。`dist/` 仅在本机可用。

## 功能索引

- [Android 开发与验证](Android.md)包括登录、缓存、草稿恢复、头像与聊天交互。[会话管理与机器人](Dialogs.md)记录归档、按范围删除及回声策略。[协议目录](../Protocol/ripple/v1/)维护线上的 Protobuf 契约。
- [连接说明](Connection.md#websocket-握手约定)允许未来浏览器通过 HTTP 建立 WebSocket，业务仍走 Protobuf RPC。Web 和 iOS 暂不开发，iOS 方向为 Swift + UIKit。

## 待完成

- 旧版 Android 存储写权限、真机长图裁剪与快速收发入场观感待复核。接入外部 AI 前按[机器人说明](Dialogs.md#ripple-bot)处理超时、计费和去重。
- 用隔离账号补测真实超时后手动重试、删除并验证关联缓存失效、长录音和视频草稿重启恢复。尚未实现持久化待发队列。
- 在 PJX110 按 [Android 验收](Android.md#共用资料页) 复核图标时序和快速返回，再检查相机、不同输入法、录音回放和长列表帧耗时。群媒体、群已读和入群审批仍未实现。附件共用容量为 128 MiB，旧附件回收仍需设计。
