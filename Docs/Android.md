# 涟音 Android 客户端

最低支持 Android 7.0（API 24）。已建立应用、虚拟页面、通用列表和 C++ 核心四个模块。双账号演示支持文字、表情、图片、语音和圆形视频。Windows CLI 可收取和保存附件。

## Release 构建和签名

从工程根目录按 [原生依赖说明](../Client_Android/lib_core/README.md) 准备 ARM64 依赖。Android Studio 与命令行默认读取仓库根目录的 `.local/native-deps/`，该目录不随 Git 同步。使用 JDK 21，配置 `ANDROID_HOME` 或本机 `local.properties` 中的 SDK 路径。SDK 37、NDK 28.2.13676358 和 CMake 3.22.1 均须已安装。

```powershell
Set-Location -LiteralPath Client_Android
.\gradlew.bat --console=plain --max-workers=4 :app:assembleRelease
```

默认产物位于 `Client_Android/app/build/outputs/apk/release/app-release.apk`。Release 使用 [Reader 的公开测试签名](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/signing/roy_pub.jks)，文件位于 `Client_Android/signing/roy_pub.jks`，配置见 [app/build.gradle.kts](../Client_Android/app/build.gradle.kts)。该身份可以由任何人复用，不能单独证明安装包来源。切勿用它签发私有版本或服务端证书。

## 启动、语言和备份

[App](../Client_Android/app/src/main/java/com/roy/android/ripple/App.kt) 在 `onCreate()` 内加载一次 `libripple.so`。JNI 桥接类只声明和调用原生接口。宿主通过 [AndroidX 的返回分发器](https://developer.android.com/guide/navigation/custom-back/predictive-back-gesture) 处理返回，清单中不再手写 `enableOnBackInvokedCallback`。

应用沿用 AppCompat 的应用内语言切换和旧系统语言偏好保存。在 [Android Gradle 配置](../Client_Android/app/build.gradle.kts) 中开启[自动生成 LocaleConfig](https://developer.android.com/guide/topics/resources/app-languages)，通过 `localeFilters` 限定支持的语言，默认资源为英语。APK 的系统语言列表为英语、日语、韩语、简体中文、繁体中文。

开启 `allowBackup` 并按 [Android 自动备份规则](https://developer.android.com/identity/data/autobackup) 限定范围。API 24–30 的 [backup_rules.xml](../Client_Android/app/src/main/res/xml/backup_rules.xml) 和 API 31 起的 [data_extraction_rules.xml](../Client_Android/app/src/main/res/xml/data_extraction_rules.xml) 仅纳入 `appearance.xml`。会话、设备标识、连接设置、证书与键盘高度均不在应用备份白名单中。

## 当前入口与帮助中心

Android 应用的 namespace 和 applicationId 均为 `com.roy.android.ripple`。当前 [LauncherActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/LauncherActivity.kt) 承载 VirtualActivity 页面栈，首次打开演示登录页，完成服务器配置后可选择 Alice 或 Bob 并申请验证码。已有本地会话时直接进入会话列表。见 [跨端联调](Connection.md)。

[ActivityLayout](../Client_Android/lib_ktv/src/main/java/lib/roy/android/ktv/widget/ActivityLayout.kt) 的 `activities` 按顺序持有 VirtualActivity 和对应 View，`currentActivity` 指向栈顶。通用尺寸换算由 [utils/Dimensions.kt](../Client_Android/app/src/main/java/com/roy/android/ripple/utils/Dimensions.kt) 提供。`routes` 从栈底到栈顶提取标识，供宿主保存状态、系统重建和主题切换使用。所有标识、参数生成和解析集中在 [RippleRoutes](../Client_Android/app/src/main/java/com/roy/android/ripple/RippleRoutes.kt)。`LauncherActivity` 依次恢复，遇到无法重建的 Activity 时停止，防止子界面脱离所依赖的上一级。例如 `dialogs → chat → profile/1002` 表示由会话列表进入私聊，再查看用户资料。恢复时检查登录状态和目标数据。单独的调试或群资料标识不能恢复调试权限或群成员身份。

应用图标已选定 05 号方案，采用紫色渐变底、白色对话气泡和三条浅紫色声波。[普通图标](../Client_Android/app/src/main/res/mipmap-anydpi/ic_ripple.xml) 与 [自适应图标](../Client_Android/app/src/main/res/mipmap-anydpi-v26/ic_ripple.xml) 共用矢量资源，系统单色主题通过气泡的三处镂空呈现声波。图标配色独立于应用内主题。

1. 在登录页的版本号上 1.2 秒内连点 5 次，输入六位调试密码进入 [DebugActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/debug/DebugActivity.kt)。输入 IPv4 和端口（默认 7443），从系统文件选择器导入单张 PEM 格式的 CA 证书，核对指纹后测试连接，再点击「保存」。只需在涟音内选择服务端窗口提示的公开 `ca.pem`，无需安装系统证书。源码根目录和解压目录的启动脚本各自生成 CA，必须与实际运行的服务端对应。参数和设备 UUID 在本机保存。测试在工作线程中调用 [RippleCore](../Client_Android/lib_core/src/main/java/com/roy/android/ripple/core/RippleCore.java)，不发送登录凭证。参阅 [联调步骤](Connection.md) 与 [原生依赖](../Client_Android/lib_core/README.md)。
2. 由登录页右上角的齿轮，或会话列表左上角的三横菜单进入 [系统设置](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/SettingsActivity.kt)，选择语言或帮助中心。使用 `lib_ktv` 虚拟页面栈，`SettingsAdapter` 基于 `lib_common` 的 BaseListAdapter。
3. [HelpCenter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/HelpCenter.kt) 只保存资源 ID，HelpPresenter 按顺序输出八组问答。帮助内容描述最终产品规则，演示版只有双账号私聊，未接入正式邮件、回执或持久化。
4. 系统设置的语言选项依次为跟随系统、英语、简体中文、繁体中文、日语、韩语。按 Reader 的应用语言切换方式更新语言，跟随系统时清除应用覆盖项。切换后重新绑定设置项和已打开的帮助内容。英语使用默认 [strings.xml](../Client_Android/app/src/main/res/values/strings.xml)，其余资源目录为 `values-zh-rCN`、`values-zh-rTW`、`values-ja`、`values-ko`。所有可见文案和无障碍说明均使用字符串资源。

## 调试入口与会话边界

Debug 和 Release 都提供相同入口。未登录时点按登录页的版本号，登录后点按侧栏底部版本号。同一入口最近 5 次点按的时间跨度不超过 1,200 毫秒时弹出密码框，触发后清空计数。弹窗获得焦点后主动调起数字键盘。输入六位固定调试密码后，工作线程通过 JNI 调用 [C++ 校验](../Client_Android/lib_core/src/main/cpp/debug_password.cpp)。输入错误会清空密码并再次调起键盘。弹窗只有「验证」按钮。返回键可收起键盘，返回键和点击弹窗外都不能取消验证。应用进入后台时会清空输入并中止校验，回到同一入口或重建窗口时重新显示空密码框。切换到其他界面会结束请求。

本机调试密码保存在 Git 忽略的 `.local/debug-password.txt` 中。按项目要求，[DebugActivity.kt](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/debug/DebugActivity.kt) 类上方的注释也记录当前调试密码，源码读者可见。常规构建只需[校验数据头文件](../Client_Android/lib_core/src/main/cpp/debug_password_data.h)，不会读取密码文件或重新生成密码。如需更换，先在该本机文件写入六位半角数字，保留开头的零，再于仓库根目录运行 `python -B tools/set_debug_password.py`，同步修改或移除旧注释后重新构建 APK。脚本每次生成 16 字节随机盐，更新 600,000 次 PBKDF2-HMAC-SHA256 的派生值。旧安装包仍使用原密码。

调试页沿用 VirtualActivity 和全局 Actionbar。已登录时可临时编辑 IPv4 和端口。点击「测试连接」会复用已配置的公开 CA 和临时生成的设备 UUID，建立独立探测连接，不带入原设备标识或登录凭据。「测试连接」不写入配置。「保存」校验地址、端口和 CA 配置，不依赖探测结果。未登录时立即启用保存的地址。已登录时新地址单独保存，原生弹窗提供「稍后」和「退出」。选择「稍后」或关闭弹窗后继续使用原连接，重启仍保持原连接。确认「退出」或以后通过侧栏退出登录时，清除旧会话，再启用新地址。重新保存当前生效的地址可撤销待切换的地址。更换 CA 需退出登录。连点边界可用 `:app:testDebugUnitTest` 运行[本地测试](../Client_Android/app/src/test/java/com/roy/android/ripple/modules/debug/DebugTapCounterTest.kt)。真机验证范围见[交接记录](Handoff.md#检查记录)。

## 共用资料页

点击侧栏头像查看自己的资料，点击聊天顶部栏头像查看对方资料。两个入口都打开 [ProfileActivity(userId)](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/profile/ProfileActivity.kt)。从私聊头像或三点按钮进入资料页时，[ProfileTransition](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/ProfileTransition.kt) 按用户 ID 匹配两端，仅头像执行 280 毫秒双向共享元素动画，昵称保留在各自界面的布局内。进入时读取头像布局完成后的实际位置，返回前记录仍在屏幕内的头像位置。侧栏、群成员入口不触发该过渡。页面沿用 VirtualActivity 栈和全局 Actionbar，重建时从 `profile/<用户 ID>` 恢复。当前只知道 Alice 和 Bob 的演示昵称，其他正整数 ID 显示占位头像、昵称不可用提示和可复制的 ID，尚未接入正式资料查询。

## 会话资料入口

聊天页右上角的三点按钮与头像共用导航。私聊按对方 ID 打开 ProfileActivity。群聊通过 [ChatTarget.Group](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatTarget.kt) 传递群 ID、名称及当前账号的 [GroupRepository](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupRepository.kt)，打开 [GroupDetailActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupDetailActivity.kt)。成员可查看资料、设置个人免打扰、退出，群主可审核入群申请或解散群。操作提交前重新检查权限，退出和解散须弹窗确认。群资料页不接收私聊消息或草稿。双账号演示暂不提供群会话或群 RPC 数据源。

## 聊天输入与附件

[ChatComposer](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatComposer.kt) 的输入框初始最小高度 40 dp，随内容增高至 5 行，之后在框内滚动。回车换行，右侧发送按钮提交。Windows 粘贴的 CRLF 在发送前统一为 LF，保留首尾换行和段间空行。单条文本上限为 4096 个 UTF-8 字节，不允许纯空白或其他控制字符。单个附件上限 16 MiB。

键盘和 [Telegram 离线表情面板](Emoji.md) 共用输入栏下方的一块区域。[ChatKeyboard](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatKeyboard.kt) 从 IME 底部插入量扣除导航栏等系统留白，按屏幕方向、可用宽度和密度把高度保存在应用私有 SharedPreferences。首次使用原有屏幕高度的 36%，限制在 144–320 dp。换面板时保留原有高度，输入法实际高度有变化时用动画过渡。输入框、消息气泡和会话摘要共用 Unicode 映射。

录音和圆形视频共用自定义 [RecordModeDrawable](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/RecordModeDrawable.kt)。内置图标为 24 dp，按钮保留 48 dp 触控区域，按下显示无边框波纹。

- 回形针只打开系统图片选择器，不申请全盘存储权限。图片按最长边不超过 2048 像素采样，校正 EXIF 方向，去除原始元数据并编码为 JPEG。透明背景铺白色，动态图仅保留静态画面。预览后点发送，保留原有文字草稿。
- 输入为空时轻点右侧按钮切换语音和视频，按住开始录制。语音需要麦克风权限，视频还需要相机权限。首次授权后要重新按住。录制不足半秒会丢弃。在线时松手即发送，离线时保留待确认的附件。
- [录制手势](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/HoldToRecord.kt) 支持左滑取消、上滑锁定。锁定后松手继续录制，可直接发送、取消或点停止后预览。返回、窗口失焦或离开页面均取消正在进行的录制。计时从录制就绪开始。
- 语音使用单声道 AAC，封装为 M4A，最长 5 分钟。[视频](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/RoundVideoRecorder.kt) 使用 CameraX，最长 60 秒，优先前置镜头，按硬件能力提供切换镜头和补光。预览和播放采用圆形裁剪，保存的标准 MP4 可能包含圆外画面。应用与 `lib_core` 使用相同的 `rippleAbi`，默认仅打包 ARM64。
- 消息内的图片可点开，语音点按播放或停止，圆形视频点按播放。离开页面停止播放，列表项解绑会取消排队中的缩略图加载，避免旧结果覆盖其他行。

[ChatPresenter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatPresenter.kt) 在同一条已鉴权的 TLS 连接上串行处理收发和下载。消息历史仅包含附件引用。图片和视频在列表可见时下载并提取缩略图，缩略图缓存在内存中，音频在点按播放后下载。应用进程退出后会丢失尚未完成的本地任务。上传和下载见 [原生传输](../Client_Android/lib_core/README.md) 和 [演示服务限制](../Server/README.md)。

## 启动与重新登录

演示登录使用服务端控制台验证码。正式邮箱验证与首次自动注册仍待开发。同一账号可同时登录一台 Android 设备和一个 Windows CLI，同平台新登录替换旧会话。

已登录用户再次启动时，根据本机账号标记，直接显示 `DialogListActivity`。不等待网络确认，不先闪现登录页。后台按 [账号协议](../Protocol/ripple/v1/auth.proto) 恢复会话。

控制器与宿主的职责见 [安全与会话恢复](Security.md)。[C++ 测试入口](../Client_Android/lib_core/src/test/cpp/session_controller_test.cpp) 为 `ripple::test::check_session_controller()`。后续测试目标需要包含 `lib_core/src/main/cpp`，并链接控制器实现。目前仅提供源码。

1. 静默调用 `ResumeSession`。只有服务器明确拒绝当前凭证，才用刷新凭证调用 `RefreshSession`。成功后更新本机加密会话信息并继续同步。
2. 任一步遇到网络断开、超时、TLS 握手失败或服务器暂时不可用（包括 5xx）时，保留主界面和加密缓存，按退避策略重试。不得绕过 TLS 校验。
3. 只有刷新重试后服务器仍明确给出不可恢复的凭证拒绝，或用户确认退出登录（`Logout`），才返回登录页。侧栏「退出登录」使用 Android 原生确认框，取消、按返回键或点按框外均保留会话，确认后无需等网络恢复。主页按返回键离开应用不触发退出登录。

## 界面与交互约定

采用 Material Design 2、MVP、纯 Kotlin 布局和 [Reader](https://github.com/iqosjay/Reader) 的 VirtualActivity 机制。这是本工程对全局 Android MVVM 和 DataBinding 规则的特例。`app` 定义泛型 `BaseActivity<P>`，其中 `P` 为 Presenter，最终继承 `VirtualActivity`。`VirtualActivity`、`BaseActivity<P>`、`BaseSettingsActivity<P>` 的构造函数均无参数。具体 Activity 实现 `route`、`presenter` 和 `titleRes` 抽象属性，基类在挂载时读取这些属性。列表使用 RecyclerView，适配器独立成文件。

默认采用 Reader 白色主题，主色 #FFFFFF，前景 #000000，页面背景 #FAF9F6，操作色 #DD2C00。初始明暗模式跟随系统。窗口只创建一个 [Actionbar](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/Actionbar.kt)，高度 56 dp，沿用 Reader 的 4 dp 阴影。虚拟页面只提供 ActionbarState，标题、操作和图标由当前页面决定，系统栏图标根据主色明暗调整。

会话列表左上角的三横菜单打开侧栏，右上角搜索按昵称或用户 ID 过滤会话。点击会话时，[ActionbarHost](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/ActionbarHost.kt) 按窗口坐标将 48 dp 的列表头像移到聊天标题旁的 40 dp 位置，返回时原路复位。双向均为 280 ms，使用 FastOutSlowIn 插值。演示资料缺少照片，当前以昵称首字母代替。

侧栏「关于」打开 [AboutActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/AboutActivity.kt)，顶部显示应用名与版本，列表提供完整邮箱、项目地址及开源许可入口。侧栏或关于页均可打开 [LicensesActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/LicensesActivity.kt)。两页经 [BaseSettingsActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/BaseSettingsActivity.kt) 继承 `BaseActivity`，复用虚拟页面栈、全局 Actionbar 和设置列表，支持按原路径返回和重建。

侧栏的「应用主题」打开独立 [ThemeActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/ThemeActivity.kt)。支持 12 个预设、聊天预览和自定义主色与强调色，长按右上角日夜图标可选跟随系统、白天或夜晚。侧栏和主题页共用 [ThemeReveal](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/ThemeReveal.kt)，深色层从按钮向外铺开进入夜晚，收拢到按钮返回白天。圆形动画 420 ms，波纹与圆边错开 56 ms。旧画面仅暂存在内存，目标页面先在同一窗口完成布局，动画结束后清除覆盖层，保留侧栏状态、主题列表位置、全局顶部栏和聊天连接。

[DayNightDrawable](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/DayNightDrawable.kt) 沿用 Reader 的 24 dp 绘制路径。月牙、圆面和八道光芒通过同一 `sunFraction` 在 240 ms 内变形。截图不含静态图标，覆盖层和实际按钮各持一个 Drawable，跟随同一动画进度，反向时插值同步反转。明暗外观相同的模式切换只保存偏好。

下列为完整产品交互目标，联系人、扫码、媒体及通话仍待实现。

- **主界面**　`DialogListActivity` 仅显示会话列表。点击右上角搜索图标，沿用 Reader 搜索框的揭露动画并允许输入。联系人图标的 FAB 按 Reader 的 `FloatingMenu` 向上展开「扫一扫」「手动添加」。扫码页参照 [MFA 扫描器](https://github.com/iqosjay/MFA/tree/8e48c547196de81aa92f824a37d73eab41006615/app/src/main/java/com/roy/android/mfa/scanner)，用 CameraX 和 ZXing 识别联系人二维码，沿用涟音的虚拟页面和 Kotlin 布局。
- **侧栏与主题**　DrawerLayout 顶部高 176dp，显示头像、昵称和 ID，右下角提供日夜切换。底部分组列出应用主题、联系人、系统设置、关于、开源许可。直接复用 Reader 的 [主题页面和揭露动画](https://github.com/iqosjay/Reader/tree/0bd63052d9a71c695546ddfce57eac286648c827/app/src/main/java/com/roy/android/reader/modules/theme)，日夜切换与主题设置共用同一揭露效果。关于页面中 [开发者邮箱](mailto:iqosjay@gmail.com) 和 [项目地址](https://github.com/iqosjay/Ripple) 均显示完整地址，点击分别打开邮件应用和浏览器。
- **会话**　通过好友申请后才能私聊或发起一对一音视频通话。`ChatActivity` 的聊天交互参考 Telegram。支持文本、Unicode 表情、图片、语音、文件、系统事件、通话记录和 @ 提及。Android 文本选择位置按 UTF-16 计，发送和显示提及时分别转换为协议的 UTF-8 字节范围和界面的 UTF-16 范围。
- **群聊**　支持直接加入或申请加入、同意或拒绝申请、退出及解散。仅展示本人在群期间的消息，重新加入不补齐离群期间的消息。个人静音不改变未读数。群聊中只有消息作者能查看该条消息的已读人数和名单。

## 邮箱登录与缓存

登录页默认输入邮箱。演示模式需显式选择 Alice 或 Bob。正式账号由服务端分配 ID，空账号不展示演示对话。验证码倒计时服从服务端，切换地址会重置挑战。网络异常重试保留操作 ID。详见 [邮箱验证](Email.md)。

[ChatHistory](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatHistory.kt) 通过独立工作线程访问 [SQLite 桥接](../Client_Android/lib_core/src/main/cpp/sqlite/)。消息与连续同步游标在同一事务中写入，保存在应用的非备份目录。加密记录绑定账号、连接身份和记录 ID。本地保存附件引用，不缓存媒体原始文件。冷启动先恢复已验证的记录，再补拉增量。退出登录后旧缓存不能跨账号重用。

## 消息与本地数据

下列状态是帮助页与后续界面共同遵守的业务定义。服务端同步进度和用户已读状态分开处理。

| 状态 | 展示条件 |
| --- | --- |
| PENDING | 本机已有待发送记录，尚未获得服务器保存确认 |
| SENT | 服务器已持久化该消息，对方可以离线 |
| DELIVERED | 接收方至少一台设备已持久化该消息 |
| READ | 接收者实际看到这一条消息，不能据此把前面的消息全部标记为已读 |
| FAILED | 发送遇到不可自动重试的错误 |

服务器持续保存消息、媒体、文件和回执，离线消息不自动过期。新设备不依赖旧设备即可恢复账号有权访问的完整历史。永久删除只移除本账号在服务器及所有设备上的副本，离线设备下次同步时生效。历史拉取、事件重放、重新登录和附件下载都不能绕过删除结果。其他用户的合法副本不变。

`lib_core` 使用 C++17、TCP Socket 和 epoll 边沿触发。TLS 1.3 保护自研 RPC 与 Protobuf 数据，使用 AES-256-GCM。4 字节大端长度只计算后续正文。服务器可以读取消息内容，帮助页面应如实说明未提供端到端加密。音视频通话采用 FFmpeg 和 Google WebRTC。JNI 桥接类使用 Java，Protobuf C++、SQLite 及其他原生依赖统一链接到 `libripple.so`。

本地使用 SQLite 官方源码，沿用 Reader 的 [Java 数据库接口](https://github.com/iqosjay/Reader/tree/0bd63052d9a71c695546ddfce57eac286648c827/lib_common/src/main/java/com/roy/android/reader/common/sqlite) 和 [JNI 实现](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/lib_common/src/main/cpp/jni_sqlite.cpp)。连接和语句仅由所属数据库线程操作。适配包名时同步更新 JNI 导出符号与异常类路径。敏感内容用 AES-GCM 加密后再绑定 BLOB，读取时校验并解密。这只保护已加密的字段。不得保留明文备份或把消息原文写入搜索索引、日志和未加密缓存。

## 接入后的验收

- 在五种语言和跟随系统模式下离线打开帮助页，核对八组问答、五种状态及换行。切换语言和深浅主题后检查页面内容，放大字号后答案应完整可读。
- 分别验证首次登录、带缓存离线冷启动、静默恢复、凭证刷新成功、刷新遇到暂时故障、明确不可恢复的拒绝以及离线主动退出。临时断网或服务端故障不能跳转到登录页。
- 接收方断网时确认「已发送」可独立出现。恢复网络并落库后才显示「已送达」。跳读后一条消息时前一条保持未读。群内第三方不可查看其他成员所发消息的已读名单或人数。
- 在旧设备不可用、退出后重新入群、另一台设备离线期间永久删除等条件下核对恢复结果。确认删除不会波及其他账号，离线设备重连后历史和附件入口不再恢复已删除内容。
