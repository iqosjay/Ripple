# 涟音 Android 客户端

最低支持 Android 7.0（API 24）。项目由应用、虚拟页面、通用列表和 C++ 核心四个模块组成。正式邮箱账号支持私聊、群文字消息、资料编辑及会话恢复。

## Release 构建和签名

从工程根目录按 [原生依赖说明](../Client_Android/lib_core/README.md) 恢复四种 ABI 的依赖。已恢复过 ARM64 的开发机也需要再执行一次恢复脚本。Android Studio 与命令行默认读取仓库根目录的 `.local/native-deps/`，该目录不随 Git 同步。本轮使用 JDK 17，JDK 21 也已用于此前的构建。请配置 `ANDROID_HOME` 或本机 `local.properties` 中的 SDK 路径。SDK 37、NDK 28.2.13676358 和 CMake 3.22.1 均须已安装。

```powershell
Set-Location -LiteralPath Client_Android
.\gradlew.bat --console=plain --max-workers=4 :app:assembleRelease
```

[gradle.properties](../Client_Android/gradle.properties) 为 app 和 lib_core 统一指定 `armeabi-v7a,arm64-v8a,x86,x86_64`，默认合成一个兼容包。命令行只调试单架构时可指定 `-PrippleAbi=arm64-v8a`，正式归档时使用默认值。默认 Release 产物位于 `Client_Android/app/build/outputs/apk/release/app-release.apk`。Debug 和 Release 在 [app/build.gradle.kts](../Client_Android/app/build.gradle.kts) 中共用 `publicSigning`，指向 [Reader 的公开测试签名](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/signing/roy_pub.jks) 文件 `Client_Android/signing/roy_pub.jks`。两个构建类型的应用 ID 相同。更改签名配置后需重新生成 APK，旧的默认 Debug 签名包不会自动更新。该身份可以由任何人复用，不能单独证明安装包来源。切勿用它签发私有版本或服务端证书。

Release 启用 R8 混淆、代码优化和资源压缩。应用 [proguard-rules.pro](../Client_Android/app/proguard-rules.pro) 保留堆栈位置，[lib_core 的消费规则](../Client_Android/lib_core/consumer-rules.pro) 保留 JNI 导出名和由 C++ 查找的构造函数。虚拟 Activity 通过代码创建，允许混淆。每次构建后将 `app/build/outputs/mapping/release/mapping.txt` 与对应 APK 摘要配对保管，后续堆栈还原必须使用同一构建的映射。不要将映射打入分发包。

[Release 检查脚本](../Client_Android/tools/check_release.py) 读取构建好的 APK 和映射，默认核对每个原生库的四种 ELF 架构、各 ABI 的 JNI 导出与 DEX 是否一致，以及 R8 混淆、构造函数、回调、内置邮箱服务公开 CA 和表情包的存储方式。单架构调试包可给检查脚本加 `--abi arm64-v8a`。上述构建完成后在同一个 PowerShell 目录下执行。

```powershell
$buildTools = Join-Path $env:ANDROID_HOME 'build-tools/37.0.0'
$nm = Join-Path $env:ANDROID_HOME 'ndk/28.2.13676358/toolchains/llvm/prebuilt/windows-x86_64/bin/llvm-nm.exe'
python -I -B tools/check_release.py --dexdump "$buildTools/dexdump.exe" --nm $nm
& "$buildTools/apksigner.bat" verify --verbose app/build/outputs/apk/release/app-release.apk
& "$buildTools/zipalign.exe" -c -P 16 4 app/build/outputs/apk/release/app-release.apk
```

## 启动、语言和备份

[App](../Client_Android/app/src/main/java/com/roy/android/ripple/App.kt) 在 `onCreate()` 内加载一次 `libripple.so`。JNI 桥接类只声明和调用原生接口。宿主通过 [AndroidX 的返回分发器](https://developer.android.com/guide/navigation/custom-back/predictive-back-gesture) 处理返回，清单中不再手写 `enableOnBackInvokedCallback`。

应用沿用 AppCompat 的应用内语言切换和旧系统语言偏好保存。在 [Android Gradle 配置](../Client_Android/app/build.gradle.kts) 中开启[自动生成 LocaleConfig](https://developer.android.com/guide/topics/resources/app-languages)，通过 `localeFilters` 限定支持的语言，默认资源为英语。APK 的系统语言列表为英语、日语、韩语、简体中文、繁体中文。

开启 `allowBackup` 并按 [Android 自动备份规则](https://developer.android.com/identity/data/autobackup) 限定范围。API 24–30 的 [backup_rules.xml](../Client_Android/app/src/main/res/xml/backup_rules.xml) 和 API 31 起的 [data_extraction_rules.xml](../Client_Android/app/src/main/res/xml/data_extraction_rules.xml) 仅纳入 `appearance.xml`。会话、设备标识、连接设置、证书与键盘高度均不在应用备份白名单中。

## 功能分包

[app](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/) 的 `main` 放宿主、侧栏和会话列表。`auth` 放登录、注册及共用的 [LoginPresenter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/auth/LoginPresenter.kt)，`session` 保存会话凭据，`connection` 管理端点和 RPC 公共操作。`contacts`、`group`、`profile` 各自管理数据同步和界面。`chat` 保留聊天页、私聊同步和协调逻辑，子包 `composer`、`message`、`recording`、`emoji` 分别负责输入栏、消息行、录制和表情。`media` 负责附件解码与播放，`storage` 负责本地缓存，`settings/cache` 负责统计与清理界面。

## 当前入口与帮助中心

应用包名为 `com.roy.android.ripple`。[LauncherActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/LauncherActivity.kt) 承载 VirtualActivity 页面栈。首次安装生成设备 UUID，使用内置邮箱入口。已有登录标记时直接进入会话列表，后台恢复会话。参见[跨端联调](Connection.md)。

[ActivityLayout](../Client_Android/lib_ktv/src/main/java/lib/roy/android/ktv/widget/ActivityLayout.kt) 的 `activities` 按顺序持有 VirtualActivity 和对应 View，`currentActivity` 指向栈顶。通用尺寸换算由 [utils/Dimensions.kt](../Client_Android/app/src/main/java/com/roy/android/ripple/utils/Dimensions.kt) 提供。`routes` 从栈底到栈顶提取标识，供宿主保存状态、系统重建和主题切换使用。所有标识、参数生成和解析集中在 [RippleRoutes](../Client_Android/app/src/main/java/com/roy/android/ripple/RippleRoutes.kt)。`LauncherActivity` 依次恢复，遇到无法重建的 Activity 时停止，防止子界面脱离所依赖的上一级。例如 `dialogs → chat → profile/1002` 表示由会话列表进入私聊，再查看用户资料。恢复时检查登录状态和目标数据。单独的调试或群资料标识不能恢复调试权限或群成员身份。

普通页面切换默认使用 220 毫秒的渐变与水平平移。新页面从右侧约一成页宽的位置淡入并移到原位，返回时当前页向右移出同样距离并淡出，上一页在原位淡入。从右到左的布局反转方向。系统返回和顶部栏返回共用退栈逻辑。首次显示、恢复页面栈和切换主题时不播放默认转场。明确指定的共享元素、自下而上等特殊动画优先，宿主可在 `onActivityChanged` 中返回 `true` 接管转场。

应用图标已选定 05 号方案，采用紫色渐变底、白色对话气泡和三条浅紫色声波。[普通图标](../Client_Android/app/src/main/res/mipmap-anydpi/ic_ripple.xml) 与 [自适应图标](../Client_Android/app/src/main/res/mipmap-anydpi-v26/ic_ripple.xml) 共用矢量资源，系统单色主题通过气泡的三处镂空呈现声波。图标配色独立于应用内主题。

1. 切换至自建服务器时，在登录页的版本号上 1.2 秒内连点 5 次，输入六位调试密码进入 [DebugActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/debug/DebugActivity.kt)。输入 IPv4 和端口，从系统文件选择器导入单张 PEM 格式的 CA 证书，核对指纹后测试连接，再点击「保存」。只需在涟音内选择服务端窗口提示的公开 `ca.pem`，无需安装系统证书。源码根目录和解压目录的启动脚本各自生成 CA，必须与实际运行的服务端对应。参数和设备 UUID 在本机保存。测试在工作线程中调用 [RippleCore](../Client_Android/lib_core/src/main/java/com/roy/android/ripple/core/RippleCore.java)，不发送登录凭证。参阅 [联调步骤](Connection.md) 与 [原生依赖](../Client_Android/lib_core/README.md)。
2. 由登录页右上角的齿轮，或会话列表左上角的三横菜单进入 [系统设置](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/SettingsActivity.kt)，选择语言或帮助中心。使用 `lib_ktv` 虚拟页面栈，`SettingsAdapter` 基于 `lib_common` 的 BaseListAdapter。
3. [HelpCenter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/HelpCenter.kt) 只保存资源 ID，HelpPresenter 按顺序输出八组问答。帮助内容描述最终产品规则。已接入好友申请、私聊和[群聊](Groups.md)。
4. 系统设置的语言选项依次为跟随系统、英语、简体中文、繁体中文、日语、韩语。按 Reader 的应用语言切换方式更新语言，跟随系统时清除应用覆盖项。切换后重新绑定设置项和已打开的帮助内容。英语使用默认 [strings.xml](../Client_Android/app/src/main/res/values/strings.xml)，其余资源目录为 `values-zh-rCN`、`values-zh-rTW`、`values-ja`、`values-ko`。所有可见文案和无障碍说明均使用字符串资源。

## 调试入口与会话边界

每份内置公开 CA 仅在 IP 和端口均与[预设地址](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/connection/ServerAddresses.kt)匹配时生效。

| 登录方式 | 服务器 | 内置公开 CA |
| --- | --- | --- |
| 邮箱登录 | `139.155.144.91:7444` | [email_ca.crt](../Client_Android/app/src/main/res/raw/email_ca.crt) |

自定义地址须先导入 CA 才能测试、保存或连接。手动导入的 CA 优先，TLS 校验失败时不会换用其他 CA 或服务器重试。应用更新保留已有设置和设备 UUID。

Debug 和 Release 都提供相同入口。未登录时点按登录页的版本号，登录后点按侧栏底部版本号。同一入口最近 5 次点按的时间跨度不超过 1,200 毫秒时弹出密码框，触发后清空计数。弹窗获得焦点后主动调起数字键盘。输入六位固定调试密码后，工作线程通过 JNI 调用 [C++ 校验](../Client_Android/lib_core/src/main/cpp/debug_password.cpp)。输入错误会清空密码并再次调起键盘。弹窗提供「取消」和「验证」。点击「取消」会结束本次请求、清空输入并关闭弹窗。即使原生校验稍后才返回，也不会再进入调试页。返回键可收起键盘，返回键和点击弹窗外都不会关闭弹窗。应用进入后台时会清空输入并中止校验，回到同一入口或重建窗口时重新显示空密码框。切换到其他界面会结束请求。

本机调试密码保存在 Git 忽略的 `.local/debug-password.txt` 中。按项目要求，[DebugActivity.kt](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/debug/DebugActivity.kt) 类上方的注释也记录当前调试密码，源码读者可见。常规构建只需[校验数据头文件](../Client_Android/lib_core/src/main/cpp/debug_password_data.h)，不会读取密码文件或重新生成密码。如需更换，先在该本机文件写入六位半角数字，保留开头的零，再于仓库根目录运行 `python -B tools/set_debug_password.py`，同步修改或移除旧注释后重新构建 APK。脚本每次生成 16 字节随机盐，更新 600,000 次 PBKDF2-HMAC-SHA256 的派生值。旧安装包仍使用原密码。

调试页沿用 VirtualActivity 和全局 Actionbar。已登录时可临时编辑 IPv4 和端口。点击「测试连接」时，应用按上述规则选择目标地址的 CA，生成临时设备 UUID，建立独立探测连接，不带入原设备标识或登录凭据。「测试连接」不写入配置。「保存」校验地址、端口和 CA 配置，不依赖探测结果。未登录时立即启用保存的地址。已登录时新地址单独保存，原生弹窗提供「稍后」和「退出」。选择「稍后」或关闭弹窗后继续使用原连接，重启仍保持原连接。确认「退出」或以后通过侧栏退出登录时，清除旧会话，再启用新地址。重新保存当前生效的地址可撤销待切换的地址。更换 CA 需退出登录。连点边界可用 `:app:testDebugUnitTest` 运行[本地测试](../Client_Android/app/src/test/java/com/roy/android/ripple/modules/debug/DebugTapCounterTest.kt)。真机验证范围见[交接记录](Handoff.md#本轮)。

## 共用资料页

点击侧栏头像查看和编辑本人资料，点击私聊顶部栏头像查看对方资料。两处都把用户 ID 传给 [ProfileActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/profile/ProfileActivity.kt)。页面沿用 VirtualActivity 栈和全局 Actionbar，重建时从 `profile/<用户 ID>` 恢复。

- 侧栏头像进入本人资料使用共享元素动画。移动时隐藏相机按钮，等侧栏完全收起、真实头像恢复后，再以 36 dp 图标中心为轴从 0 缩放到 1，时长 160 ms。按钮仍有 48 dp 点击区域。返回时普通渐隐并水平滑出，侧栏保持关闭。会话列表进入聊天双向均使用普通转场。
- 在本人或他人资料页点头像可放大。共用 [ChatMediaPreview](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/media/ChatMediaPreview.kt)，从圆形头像展开到完整图片。双指缩放（1–4 倍），拖动查看，单击图片、顶部返回箭头或系统返回键收起。缩略图先参与过渡，按用户和头像文件标识异步读取本机加密原图。头像变更或离开资料页会关闭预览。Ripple Bot 放大应用图标，只有姓名首字的占位图不响应。右下角相机独立更换头像。
- 验收时分别使用照片和默认头像，观察移动途中有无相机图标提前出现。头像移动中、按钮放大中分别快速返回再进入，确认按钮不会消失或停在半大状态。查看对方资料时不显示相机按钮。
- 从私聊进入时，[ProfileTransition](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/ProfileTransition.kt) 以用户 ID 匹配聊天顶部栏和资料页的头像，保留 280 毫秒双向共享元素动画，昵称留在各自界面。资料头像已滚出视口时跳过共享动画。群成员入口不触发该过渡。

- 本人资料页可复制用户 ID。登录后可修改昵称、更换或移除头像。昵称去除首尾空白后为 1–32 个 Unicode 码点，拒绝控制字符和双向文本控制符。查看他人资料时没有编辑入口。
- 更换头像可使用相机拍照或从相册选图。相机通过仅限头像缓存目录的 FileProvider 写入临时文件。读取上限为 16 MiB，选图后进入独立的 [AvatarCropActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/profile/AvatarCropActivity.kt)。校正 EXIF 方向，支持拖动、双指缩放、重置和圆形预览。保存时从原始图片选区生成 512 × 512 的 JPEG，移除原始元数据，最大 1 MiB。本人头像在裁剪页提交，收到服务端确认后返回，资料页及侧栏复用同步后的头像。群创建时裁剪结果仅回填表单。移除头像需要再次确认。
- [ProfileSync](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/profile/ProfileSync.kt) 通过已鉴权连接同步资料和可见头像。文件标识未变时复用内存缩略图。更换头像或退出账号后不沿用旧图。登录用户可以读取当前公开头像，头像移除后旧文件不再可通过用户 ID 下载。

## 会话资料入口

聊天页点击顶部栏头像进入详情。私聊按对方 ID 打开 ProfileActivity。群聊通过 [ChatTarget.Group](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatTarget.kt) 传递群 ID、名称及当前账号的 [GroupRepository](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupRepository.kt)，打开 [GroupDetailActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupDetailActivity.kt)。[GroupSync](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupSync.kt) 按登录账号管理群与群内草稿。点击群头像查看群介绍、群号和成员，成员可设置个人免打扰或退出，群主可解散群，退出和解散需弹窗确认。首版仅支持自由加入。群消息复用多行输入、表情和文本选择，隐藏附件、录制、回执与删除入口。点「加载更早的消息」按 40 条向前读取。详见[群聊](Groups.md)。

## 聊天输入与附件

[主页空闲预备](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatViewCache.kt) 在主线程消息队列空闲时逐个创建空白控件，最多准备 1 个输入框、2 个按钮和收发各 6 个消息行。列表滚动时暂停，主页停止时移除调度。未命中时直接创建，不阻塞点击等待缓存，也不读取聊天记录或表情资源。已有消息按原流程立即展示。首次异步返回的历史若赶上页面转场，只保留最新快照，转场结束后的下一帧再绑定。离开页面时取消待显示的结果。

[ChatComposer](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/composer/ChatComposer.kt) 的输入框初始最小高度 40 dp，随内容增高至 5 行，之后在框内滚动。回车换行，右侧发送按钮提交。Windows 粘贴的 CRLF 在发送前统一为 LF，保留首尾换行和段间空行。单条文本上限为 4096 个 UTF-8 字节，不允许纯空白或其他控制字符。单个附件上限 16 MiB。

[ChatActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatActivity.kt) 使用垂直布局，消息区高度为 0 且权重为 1，输入栏包裹内容。外层聊天页只处理系统栏，输入栏下的占位 View 跟随 IME 动画调整高度。消息区跟着缩短或恢复。`LinearLayoutManager.stackFromEnd` 打开后，常规重新布局会按可用高度变化调整底部锚点，保持气泡与底边的距离。无需再按键盘高度手动滚动。主动回到最新消息与重进时恢复位置各自处理。

键盘和 [Telegram 离线表情面板](Emoji.md) 共用输入栏下方的一块区域。[ChatKeyboard](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/composer/ChatKeyboard.kt) 从 IME 底部插入量扣除导航栏等系统留白，按屏幕方向、可用宽度和密度把高度保存在应用私有 SharedPreferences。首次使用原有屏幕高度的 36%，限制在 144–320 dp。换面板时保留原有高度，输入法实际高度有变化时用动画过渡。输入框、消息气泡和会话摘要使用 Unicode 文本。首次点击笑脸先展开面板，再异步加载目录和表情资源。首屏表情就绪后按从左到右、从上到下的顺序错开弹出。未打开时不初始化面板。笑脸和键盘通过自绘 Drawable 动画切换，录音与发送图标缩放淡变。语音播放自然结束后恢复播放按钮。

录音和圆形视频共用自定义 [RecordModeDrawable](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/recording/RecordModeDrawable.kt)。内置图标为 24 dp，按钮保留 48 dp 触控区域，按下显示无边框波纹。

- 私聊点击回形针直接调用系统图片选择器，不申请相册读取权限。系统选择器打开期间保留发起选图的聊天页引用，返回时核对登录状态与当前聊天页，取消时不更改草稿。图片按最长边不超过 2048 像素采样，校正 EXIF 方向，去除原始元数据并编码为 JPEG。透明背景铺白色，动态图仅保留静态画面。预览后点发送，保留原有文字草稿。输入栏的图片点击区域为 48 dp，居中的缩略图为 36 dp，四周留 6 dp 空隙。输入栏和缩略图圆角均为 12 dp。图片不重复显示文字标签。点缩略图可进入全屏预览。
- 输入为空时轻点右侧按钮切换语音和视频，按住开始录制。语音需要麦克风权限，视频还需要相机权限。首次授权后要重新按住。录制不足半秒会丢弃。在线时松手即发送，离线时保留待确认的附件。
- [录制手势](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/recording/HoldToRecord.kt) 支持左滑取消、上滑锁定。锁定后松手继续录制，可直接发送、取消或点停止后预览。返回、窗口失焦或离开页面均取消正在进行的录制。计时从录制就绪开始。
- 列表里的语音气泡上下内边距由 6 dp 调为 4 dp，保留 44 dp 的正文最小高度。[语音图标](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/media/VoicePlaybackDrawable.kt) 在播放和停止之间以 180° 旋转同步变形。播放时才在气泡内展开可拖动的进度条，显示已播放时间。按住暂停并预览时间，松开后从目标位置继续播放。播完、停止、切换消息、失去音频焦点或列表项被回收时收起进度条。录音草稿继续使用输入区原来的预览控件。
- 语音使用单声道 AAC，封装为 M4A，最长 5 分钟。[视频](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/recording/RoundVideoRecorder.kt) 使用 CameraX，最长 60 秒，优先前置镜头，按硬件能力提供切换镜头和补光。预览和播放采用圆形裁剪，保存的标准 MP4 可能包含圆外画面。应用与 `lib_core` 使用相同的 `rippleAbi`，默认将 armeabi-v7a、arm64-v8a、x86、x86_64 打入同一个 APK。
- 点按图片或圆形视频时，[ChatMediaPreview](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/media/ChatMediaPreview.kt) 从气泡内的缩略图或视频封面展开，过渡时长 280 毫秒。大图按比例完整显示，支持双指放大至 4 倍及拖动。视频封面在首帧开始渲染时让位给圆形播放器。语音点按播放或停止。
- 点按预览或返回时按消息 ID 重新查找气泡，目标仍可见时收回原处。消息被删除、页面退出或目标已离屏时直接清理预览。预览期间暂停可见已读判定和新消息自动跟随，列表项解绑会取消缩略图加载。

[ChatPresenter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatPresenter.kt) 在同一条已鉴权的 TLS 连接上串行处理收发、回执、删除、资料和下载。历史只存附件引用。列表可见时下载图片和视频并提取缩略图，私聊语音在可见区域停留 220 ms 后允许低优先级预取，预取上限 2 MiB。点播时先读本地，未命中可复用当前下载。发送和交互请求优先于尚未发起的预取。同一 RPC 连接上已经开始的传输不会被强行中断。当前待发队列、已读上报、删除和资料编辑请求只保存在内存中，进程被终止时未完成的操作可能丢失。已获得服务器确认的内容可由重新同步恢复。上传和下载见 [原生传输](../Client_Android/lib_core/README.md) 和 [服务端说明](../Server/README.md)。

### 草稿与待发消息

[ChatDrafts](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/storage/ChatDrafts.kt) 按私聊正 ID、群聊负 ID 区分会话。私聊保存文字、Unicode 表情和一份准备完成的图片、语音或视频，群聊保存文字和表情。输入栏返回、切换会话、清除缓存均保留草稿。点 × 只移除附件，清空文字只移除文字。正在录制的内容仍按录制手势的取消规则处理。选图在后台完成处理时，结果只写回原会话。

[DraftStore](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/storage/DraftStore.kt) 使用应用私有的 `drafts.sqlite`，由客户端 SQLite 封装串行读写。Android Keystore 保护独立草稿密钥，数据通过 AES-GCM 绑定账号、服务器、CA、设备、会话和字段。登出后清理内存索引，同一设备重新登录原账号可重新打开该账号的密文。文字在离开聊天、发送或清空时按账号同步，未发送附件留在本机。草稿不纳入缓存清理和附件容量淘汰。见[同步时机与冲突处理](Dialogs.md#文字草稿的保存时机)。首页仅加载文字与附件类型并以强调色显示。私聊图片摘要和图片草稿使用 Material 相册图标，列表不下载原图。服务端当前用画框表情表示图片摘要，同一表情单独作为整条私聊文本发送时，首页也可能将其显示为图片图标，聊天正文不变。

点发送后，提交的内容从输入栏转入 [Outbox](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/message/Outbox.kt)。本地行使用负 ID，重试沿用原客户端 UUID，按会话、发送者及 UUID 与服务端历史合并。相同文本可以连续发送。发送中的图标为时钟，失败时显示红色重试按钮，点击后保留后来输入的新草稿。当前重试行只保留在本次进程中。群聊没有逐成员送达或已读展示。

## 私聊已读、未读和删除

交互参考 [Telegram Android 的 ChatActivity](https://github.com/TelegramMessenger/Telegram-Android/blob/master/TMessagesProj/src/main/java/org/telegram/ui/ChatActivity.java)。时间显示在气泡下方。单条消息显示自己的时间。同一发送者在本地同一天内连续发言，相邻两条间隔不超过 5 分钟时，只显示最后一条的时间。换人、跨日、时间倒退或间隔超过 5 分钟会重新分组。插入、翻页和删除需要刷新相邻项。发出的私聊逐条显示回执，单勾表示服务端已保存，普通双勾表示服务端已报告送达，强调色双勾表示对方已读。缺少送达回执时可直接从已发送变为已读。会话列表只统计对方发来、仍可见且未读的消息，超过 99 条显示「99+」，无障碍说明提供实际数量。

[VisibleMessages](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/message/VisibleMessages.kt) 仅在私聊处于前台、窗口有焦点、列表静止且没有被预览或录制界面遮挡时检查实际可见的气泡。至少展示气泡和列表两者较小高度的一半，稳定 250 毫秒后再核对。图片和视频需已显示缩略图。切换页面、返回手势、失焦或进入后台时停止判定。滚动经过、预加载以及只看到日期分隔符都不会触发已读。每次只提交实际看到的消息 ID，每批最多 256 条，同步游标不参与未读数计算。

长按消息正文可拖动系统选区手柄，复制选中的文字或全选。选区菜单的「删除消息」针对整条消息，仍需二次确认。长按文字气泡留白可复制原文或删除，长按图片、语音或圆形视频可删除。默认只删除当前账号的服务器副本，其他设备下次同步时移除。本人发送的私聊消息可勾选「同时为对方删除」，默认不勾选。对方自行保存的文件或截图不受影响。

删除成功后按消息身份移除对应行，单条删除走 `BaseListAdapter.removeItem` 和差异更新，保留移除和移动动画。同步清除关联附件与解码预览，更新可见窗口与会话摘要，重新计算未读、时间和日期分隔。删除范围与撤回限制见[消息说明](Message.md)。

## 启动与重新登录

正式账号注册时申请邮箱验证码，注册完成后以邮箱和密码登录。连接信息和调试入口见[调试入口与会话边界](#调试入口与会话边界)。

登录与注册的邮箱、密码和确认密码使用 [LoginField](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/auth/LoginField.kt) 的 MD2 描边样式。表单错误显示在对应字段下方，描边标红并聚焦。密码长度按 Unicode 码点计数。更正后移除错误，保留密码可见性开关。验证码错误由六格描边和下方文字共同提示。

注册使用 [LoginCodeInput](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/auth/LoginCodeInput.kt)。六格按可用宽度居中，预留焦点描边。输入或粘贴到六位时收起键盘，提交仍由用户确认。旋转时，宿主保留原登录请求和倒计时，另用 [LoginDraft](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/auth/LoginDraft.kt) 暂存密码、确认密码和已输入的数字。仅恢复到同一服务、账号和表单，验证码还要求同一次验证。恢复或丢弃后擦除临时字符数组。密码与验证码不进入 Bundle、路由或磁盘，进程被回收后需重填。

已登录用户再次启动时，根据本机账号标记，直接显示 `DialogListActivity`。不等待网络确认，不先闪现登录页。后台按 [账号协议](../Protocol/ripple/v1/auth.proto) 恢复会话。

控制器与宿主的职责见 [安全与会话恢复](Security.md)。[C++ 测试入口](../Client_Android/lib_core/src/test/cpp/session_controller_test.cpp) 为 `ripple::test::check_session_controller()`。后续测试目标需要包含 `lib_core/src/main/cpp`，并链接控制器实现。目前仅提供源码。

1. 静默调用 `ResumeSession`。只有服务器明确拒绝当前凭证，才用刷新凭证调用 `RefreshSession`。成功后更新本机加密会话信息并继续同步。
2. 任一步遇到网络断开、超时、TLS 握手失败或服务器暂时不可用（包括 5xx）时，保留主界面和加密缓存，按退避策略重试。不得绕过 TLS 校验。
3. 只有刷新重试后服务器仍明确给出不可恢复的凭证拒绝，或用户确认退出登录（`Logout`），才返回登录页。侧栏「退出登录」使用 Android 原生确认框，取消、按返回键或点按框外均保留会话，确认后无需等网络恢复。主页按返回键离开应用不触发退出登录。

## 界面与交互约定

采用 Material Design 2、MVP、纯 Kotlin 布局和 [Reader](https://github.com/iqosjay/Reader) 的 VirtualActivity 机制。这是本工程对全局 Android MVVM 和 DataBinding 规则的特例。`app` 定义泛型 `BaseActivity<P>`，其中 `P` 为 Presenter，最终继承 `VirtualActivity`。`VirtualActivity`、`BaseActivity<P>`、`BaseSettingsActivity<P>` 的构造函数均无参数。具体 Activity 实现 `route`、`presenter` 和 `titleRes` 抽象属性，基类在挂载时读取这些属性。所有原生列表均使用 [RecyclerListView](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/RecyclerListView.kt)，适配器独立成文件。

列表参考 [Reader](https://github.com/iqosjay/Reader/tree/0bd63052d9a71c695546ddfce57eac286648c827/lib_common/src/main/java/com/roy/android/reader/common/widgets) 的做法，挂载时观察适配器，切换适配器或脱离窗口时解除旧观察。空列表使用 [EmptyView](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/EmptyView.kt) 显示图标、说明和可选提示。占位图不占用列表位置，也不参与已读统计。无会话、搜索无结果、联系人为空和私聊暂无消息各有对应的插图或图标。键盘弹出时优先保留文本。连接中和表情分类条等非内容区域按需关闭占位。

默认采用 Reader 白色主题，主色 #FFFFFF，前景 #000000，页面背景 #FAF9F6，操作色 #DD2C00。初始明暗模式跟随系统。窗口只创建一个 [Actionbar](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/Actionbar.kt)，操作区高 56 dp。导航和操作图标为 24 dp，四周各留 8 dp，圆形遮罩将波纹限制在直径 40 dp 内，触控区域为 48 × 48 dp。状态栏与 Actionbar 在同一容器内，同色无分界，4 dp 阴影只投到容器下方。DrawerLayout 只包裹下方的页面区域，左右和底部安全距离由外层统一处理。虚拟页面只提供 ActionbarState，标题、操作和图标由当前页面决定，系统栏图标根据主色明暗调整。搜索的圆形展开、收起与颜色过渡仅影响 56 dp 操作区，状态栏继续使用主题主色。

[MenuDrawable](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/MenuDrawable.kt) 统一绘制三横线、返回箭头和叉号。用返回与关闭两个权重插值三笔的端点、旋转角和中线长度，两个权重都为零时显示菜单。侧栏跟手拖动和页面切换直接传入进度。长按进入选择时从当前形状变为叉号，退出恢复原形。完整过渡 200 ms，中途反向按剩余距离缩短。右侧四个按钮独立使用 [PopMotion](../Client_Android/app/src/main/java/com/roy/android/ripple/utils/PopMotion.kt) 的同一个动画时钟，多选数量变化不会重播。下拉归档与删除范围见[会话操作](Dialogs.md#android-操作)。

首页连接中、断线和恢复均只更新 Actionbar 标题。断开时点标题重试，恢复后显示应用名称。顶栏占用高度固定，会话列表不让位。侧栏列表图标取主题强调色并校正对比度，菜单和返回图标沿用顶栏配色。退出登录使用普通列表项样式并保留确认框。

主页右下角的 [FloatingMenu](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/FloatingMenu.kt) 参考 Reader。点击加号旋转 135 度，遮罩上展开「扫一扫」「联系人」「群聊」三项。动作容器覆盖整个列表，底部预留主按钮及间距。可用高度不足 344 dp 且宽度至少 288 dp 时，三项横向排列。子按钮沿主按钮中心展开，放大到 1.2 倍后回到原尺寸，收起时直接缩至加号下方，反向操作从当前尺寸和位置继续。点遮罩、按返回键收起，搜索时隐藏。

「联系人」沿用主界面右侧搜索按钮和展开动画。输入对方的公开用户 ID 后，按键盘搜索或回车收起键盘并查询。输入过程中不联网查询。已发送的申请显示等待状态，收到的申请可从侧栏「陌生人」处理，尚未添加的用户右侧显示圆形添加按钮。邮箱服务已接入 [FindUser](../Protocol/ripple/v1/user.proto)。

「扫一扫」进入 [ScanActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/scan/ScanActivity.kt)，仅请求相机权限。取景区沿用 MFA 的遮罩、四角、渐变扫描线、提示和手电筒，顶栏可从相册选图识别。CameraX 将亮度帧交给本机 ZXing Core，退出时释放本页绑定。侧栏头像 → 本人资料 → 我的二维码，或群聊头像 → 群资料 → 右上角二维码，均打开 [QRCodeActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/scan/QRCodeActivity.kt)。个人码打开用户查询，点添加图标才会发送申请。群码预填群号，点加入才会提交，已有成员直接打开群聊。

[RippleCode](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/scan/RippleCode.kt) 仅接受 `ripple://v1/<服务标识>/<user 或 group>/<正整数 ID>`。服务标识取当前生效的 `IP:端口` 的 SHA-256 前 10 字节，按小写十六进制编码。用不同地址访问同一服务也会被区分。个人码参照 MFA，以白色为底，调整主题主色明度以确保对比度至少为 7:1。码中不含邮箱、会话或密钥。二维码不授予权限，不触发外部链接，用户查询和入群仍由服务器校验。底部「保存到相册」将二维码等倍放大，保留白色静区并关闭滤波，以 PNG 写入 `Pictures/Ripple`。Android 10 及以上通过 MediaStore 待发布记录写入，失败时清除残留。Android 7–9 仅在保存时申请写入权限。

「群聊」进入 [GroupCreateActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupCreateActivity.kt)，沿用全局 Actionbar，路由为 `dialogs → group/create`。页面包含带相机入口的圆形头像、群名称、多行选填介绍、长度提示及创建按钮。可切换到按号加入，返回时恢复输入。[GroupCreatePresenter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupCreatePresenter.kt) 跟随当前账号，保留尚未提交的草稿和待确认操作。选图复用系统文档选择器，后台处理图像，页面停止时取消解码。建群成功后关闭表单并打开目标群。

聊天和群聊页保留自身的连接提示。首页不会在列表上方插入提示行。

侧栏「关于」打开 [AboutActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/AboutActivity.kt)，顶部显示应用名与版本。设置与关于按强调色小标题分组，联系开发者和项目开源地址各有标题和地址副标题。侧栏或关于页均可打开 [LicensesActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/LicensesActivity.kt)。两页经 [BaseSettingsActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/BaseSettingsActivity.kt) 继承 `BaseActivity`，复用虚拟页面栈、全局 Actionbar 和设置列表，支持按原路径返回和重建。

点击任一组件后进入 [LicenseDetailActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/LicenseDetailActivity.kt)。[许可清单](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/LicenseNotice.kt) 按稳定组件标识关联包含 ZXing 在内的 11 项离线许可，标题为许可名，副标题为组件名。正文可滚动、选择、复制。详情只从许可列表恢复，不把保存的路由当成文件路径。邮箱和 GitHub 联系入口沿用原行为。

正文取自工程根目录的 LICENSE、随包的 Telegram 表情 NOTICE 和 LICENSE、Abseil 的 Apache 2.0 全文、Protobuf 及 utf8_range 的 LICENSE、SQLite 源文件的版权声明。升级组件时同步核对 [正文资源](../Client_Android/app/src/main/assets/licenses/)。

侧栏的「应用主题」打开独立 [ThemeActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/ThemeActivity.kt)。支持 12 个预设、聊天预览和自定义主色与强调色，长按右上角日夜图标可选跟随系统、白天或夜晚。侧栏和主题页共用 [ThemeReveal](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/ThemeReveal.kt)，深色层从按钮向外铺开进入夜晚，收拢到按钮返回白天。圆形动画 420 ms，波纹与圆边错开 56 ms。旧画面仅暂存在内存，目标页面先在同一窗口完成布局，动画结束后清除覆盖层，保留侧栏状态、主题列表位置、全局顶部栏和聊天连接。

[DayNightDrawable](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/DayNightDrawable.kt) 沿用 Reader 的 24 dp 绘制路径。月牙、圆面和八道光芒通过同一 `sunFraction` 在 240 ms 内变形。截图不含静态图标，覆盖层和实际按钮各持一个 Drawable，跟随同一动画进度，反向时插值同步反转。明暗外观相同的模式切换只保存偏好。

「+ → 联系人」与侧栏「联系人」使用 [ContactsActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/contacts/ContactsActivity.kt)。从加号进入后，点右上角搜索图标输入对方 ID。邮箱账号向本服务的其他用户发起申请，对方从侧栏「陌生人」点击申请同意或拒绝。菜单和对应条目上的红色数字只统计本账号未查看的收到申请。进入「陌生人」标记为已查看，待处理状态不变。点击好友资料页底部「发送消息」进入私聊，可收发文字、载入历史、按可见消息标为已读、删除本账号副本或撤回自己的消息。邮箱私聊提供附件选择、按住录音、切换圆形视频、消息预览和播放控件。下载和发送均绑定最初的好友及会话，切换好友时不带入未发送的附件。私聊资料页的「发消息」返回已有会话，保留当前草稿和滚动位置。本人资料页提供头像编辑入口和可复制的用户 ID。

私聊使用浅暖色背景、圆角输入栏和紧凑气泡。发送侧重试容器允许阴影绘制到边界外，时间按连续消息分组显示在气泡下方。跟随列表底部时，[ChatItemAnimator](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/message/ChatItemAnimator.kt) 在首次绘制前把尾部新行移到可视区下方，与原有行一起向上移动。首次加载、向前翻页与回执替换不重播入场动画。语音条的波形图标用作媒体类型标识，不代表实际振幅。

下列为完整产品的交互目标。通话、入群审批和群已读回执仍待实现。

- **主界面**　`DialogListActivity` 仅显示会话列表。点击右上角搜索图标，沿用 Reader 搜索框的揭露动画并允许输入。加号按 Reader 的 `FloatingMenu` 展开「扫一扫」「联系人」「群聊」。扫码页参照 [MFA 扫描器](https://github.com/iqosjay/MFA/tree/8e48c547196de81aa92f824a37d73eab41006615/app/src/main/java/com/roy/android/mfa/scanner)，用 CameraX 和 ZXing 识别个人码和群码，沿用涟音的虚拟页面和 Kotlin 布局。
- **侧栏与主题**　DrawerLayout 顶部高 176dp，显示头像、昵称和 ID，右上角提供日夜切换。底部分组列出应用主题、联系人、系统设置、关于、开源许可。直接复用 Reader 的 [主题页面和揭露动画](https://github.com/iqosjay/Reader/tree/0bd63052d9a71c695546ddfce57eac286648c827/app/src/main/java/com/roy/android/reader/modules/theme)，日夜切换与主题设置共用同一揭露效果。关于页面中 [开发者邮箱](mailto:iqosjay@gmail.com) 和 [项目地址](https://github.com/iqosjay/Ripple) 均显示完整地址，点击分别打开邮件应用和浏览器。
- **会话**　通过好友申请后才能私聊或发起一对一音视频通话。`ChatActivity` 的聊天交互参考 Telegram。支持文本、Unicode 表情、图片、语音、文件、系统事件、通话记录和 @ 提及。Android 文本选择位置按 UTF-16 计，发送和显示提及时分别转换为协议的 UTF-8 字节范围和界面的 UTF-16 范围。
- **群聊**　支持直接加入或申请加入、同意或拒绝申请、退出及解散。仅展示本人在群期间的消息，重新加入不补齐离群期间的消息。个人静音不改变未读数。群聊中只有消息作者能查看该条消息的已读人数和名单。

## 邮箱登录与缓存

注册挑战绑定账号、设备及服务。更换服务后不复用挑战。旧内置地址只有在未手动指定 CA 时才切换到当前 7444 入口。保留原 Android Keystore 别名以读取既有正式会话。

[ChatHistory](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/storage/ChatHistory.kt) 在应用私有 SQLite 中按账号与会话保存加密的首条可见消息 ID 和顶部偏移。私聊和群聊分区。离开聊天时记录位置，重进或杀进程后按锚点读取授权历史，支持向前和向后分页。退出账号清理位置。阅读位置只用于定位，不产生已读回执。私聊复用有限数量的内存窗口。

[首页快照](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/storage/HomeCache.kt) 与阅读位置共用私有 SQLite 文件和数据库线程。读取会话凭据后优先恢复本人资料、正式联系人、私聊和群聊摘要、未读数与头像。本人头像和最近 16 条会话的头像优先解码，其他图片在需要时按头像标识读取。头像以独立加密行保存，标识变化或移除后淘汰旧图。首页等首轮列表同步完成后才判断是否展示空数据提示。缓存不赋予群聊权限，也不推进同步游标。完整历史仍由服务端提供。

[附件缓存](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/storage/AttachmentCache.kt) 以私聊对象和消息 ID 定位，先核对当前会话和消息，再校验文件标识、长度和 SHA-256。密文总量默认最多 32 MiB，按最近使用顺序淘汰。主动删除成功时移除对应附件和缩略图，刷新时清理已不在列表中的私聊。缓存使用独立的 AES-GCM 用途标识，与账号、设备和服务器端点绑定。缓存损坏按未命中处理，退出登录或确定鉴权失效后随阅读位置一起清理。

### 缓存管理

登录后进入「设置 → 缓存管理」。[CacheActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/cache/CacheActivity.kt) 在转场完成后逐项统计语音、图片和头像、视频、文件、消息摘要。数字、图例和分段条使用同一动画进度。磁盘数字按 SQLite 加密字段的实际长度统计，未计数据库页与索引开销。解码预览的内存另列，文本项只统计已缓存的首页快照。可勾选类别并二次确认清理，取消时不删数据。登录凭据、草稿、阅读位置和服务端记录均保留。

## 消息与本地数据

下列状态是帮助页与后续界面共同遵守的业务定义。服务端同步进度和用户已读状态分开处理。

| 状态 | 展示条件 |
| --- | --- |
| PENDING | 本机已有待发送记录，尚未获得服务器保存确认 |
| SENT | 服务器已持久化该消息，对方可以离线 |
| DELIVERED | 接收方至少一台设备已持久化该消息 |
| READ | 接收者实际看到这一条消息，不能据此把前面的消息全部标记为已读 |
| FAILED | 发送遇到不可自动重试的错误 |

服务器持续保存消息、媒体、文件和回执，离线消息不自动过期。新设备不依赖旧设备即可恢复账号有权访问的完整历史。删除范围以用户确认的选项为准。历史拉取、事件重放、重新登录和附件下载都要遵守服务端的可见性限制。详见[同步与删除](Synchronization.md)。

`lib_core` 使用 C++17、TCP Socket 和 epoll 边沿触发。TLS 1.3 保护自研 RPC 与 Protobuf 数据，使用 AES-256-GCM。4 字节大端长度只计算后续正文。服务器可以读取消息内容，帮助页面应如实说明未提供端到端加密。音视频通话采用 FFmpeg 和 Google WebRTC。JNI 桥接类使用 Java，Protobuf C++、SQLite 及其他原生依赖统一链接到 `libripple.so`。

本地使用 SQLite 官方源码，沿用 Reader 的 [Java 数据库接口](https://github.com/iqosjay/Reader/tree/0bd63052d9a71c695546ddfce57eac286648c827/lib_common/src/main/java/com/roy/android/reader/common/sqlite) 和 [JNI 实现](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/lib_common/src/main/cpp/jni_sqlite.cpp)。连接和语句仅由所属数据库线程操作。适配包名时同步更新 JNI 导出符号与异常类路径。敏感内容用 AES-GCM 加密后再绑定 BLOB，读取时校验并解密。这只保护已加密的字段。不得保留明文备份或把消息原文写入搜索索引、日志和未加密缓存。

## 2026-12-26 验证

- 20:23 最终四架构 Release 已通过 `adb install -r` 覆盖安装并启动于 PJX110。手机与 [归档 APK](../Builds/Android/Ripple.apk) 的 SHA-256 均为 `d326aebd6d003b227f962a3c71e16ec34a8d204800df1a12f6c132fb30a3d37f`。Android 宿主测试 125 项全部通过，Debug Lint 0 错误、49 个警告。R8、16 KiB ZIP 对齐、每架构 58 个 JNI 导出、3 个构造器和 7 个回调通过。APK 无相册读取权限。
- `MenuShapeTest` 检查三个端点、全部六个方向及变形中途换目标。隔离模拟器放慢动画抽帧核对菜单到叉号再返回，验证在首页和归档页点击叉号退出选择。归档入口下拉不足、回收后松手、拉过阈值松手、上滑隐藏、左右滑动和侧栏跟手均已核对。真机复核了从中间右滑和长按选择。双向清空仅使用隔离会话测试。
- 模拟器验证本人头像从圆形展开到完整图片，点图、顶栏返回及系统返回均能收起。大图显示期间无障碍树隐藏底层编辑项。关闭后相机可打开拍照和相册菜单。只有首字的资料页不打开预览。缩放锚点、拖动边界及换入原图时保留视野由 `PreviewViewportTest` 覆盖，双指缩放手感待真机复核。
- 19:33 交付版已覆盖安装 PJX110，SHA-256 与当时的归档包一致。真机通过正式服务检查机器人联系人、资料页、发送与回声、已读、发送气泡下沿阴影和长按工具栏。未修改真实头像、其他会话或相册。
- 19:33 版本的 115 项宿主测试全部通过。Debug Lint 0 错误、52 警告。四架构通过 16 KiB ZIP 对齐与 R8 检查，每个架构核对 58 个 JNI 导出，另核对 3 个构造器和 7 个回调。无读取相册权限。
- 隔离测试包复用相同界面和核心，使用测试端点、证书和独立包名。模拟器核对长图拖动选区、提交后资料及侧栏一致、二维码写入相册、机器人图标与回声、草稿离开时提交及重启恢复。验证多选、置顶、免打扰、左滑归档、重启后下拉进入归档、移出及删除会话后从联系人找回历史。放慢动画采样观察新消息从底部进入，所取画面未见气泡重叠。旧版外部存储写权限和真机动效观感待复核。
- 上一版四架构 Release 对应的 Android 宿主单元测试 107 项通过，新增本地跨日、夏令时、表情弹出峰值和逐项间隔用例。修复主题预览的两处示例 ID 格式参数后，Debug Lint 为 0 错误、46 警告。R8、JNI、动态库与 16 KiB ZIP 对齐检查通过，APK 权限清单未声明读取相册的权限。此前宿主 C++ 测试 3 项通过。未单独验签。
- PJX110 真机对比 `b0bd701` 和首开优化中间版，各冷启动 3 次，启动后等待约 2 秒，再从首页进入同一已读会话。用 `dumpsys gfxinfo framestats` 读取 Flags 为 0 的帧，统计 FrameCompleted 与 IntendedVsync 的差。每轮的最慢帧为 76.40、60.82、36.21 ms 和 26.41、41.63、47.60 ms，中位数从 60.82 降到 41.63 ms。中间版最慢帧仍在首批消息布局时。样本很小，包含设备负载波动，不代表点击至显示的总耗时。
- 隔离模拟器使用同一套应用代码、本地 TLS 证书和合成数据。验证昵称、拍照、相册选择与保存、移除头像后重启恢复、侧栏返回、二维码入口、表情输入、设置与关于、语音自然结束重置。断线和恢复后首条会话的屏幕坐标保持不变。重进私聊和进程重启均恢复原消息和偏移。
- 聊天页性能采样使用同一 x86_64 模拟器、隔离服务和约 180 条合成消息，每个版本首次进入后重复打开 8 次。`dumpsys gfxinfo framestats` 读取 Flags 为 0 的帧。起点为 IntendedVsync。以 SwapBuffers 为终点时，基线 `58a0be1` 的 88 帧中位数和 P95 为 58.5 / 142.2 ms，最终测试版 87 帧为 47.5 / 69.4 ms。最终测试版的 FrameCompleted 中位数和 P95 为 79.3 / 103.2 ms，基线没有保留这一列。模拟器有负载波动，最终数据还多一条语音，不能据此推断真机端到端耗时。
- 本轮多次在 PJX110 覆盖安装。中间版验证了系统选图及取消返回、发送图标可见、语音拖动与播放结束复位、缓存管理分类及取消清理。未对真实聊天执行发送、删除或缓存清理。宿主用例覆盖超时重试、迟到回执、账号及设备隔离、缓存清理和草稿恢复。
- 18:14 覆盖安装交付版至 PJX110，安装后的 APK 与 `Builds/Android/Ripple.apk` 的 SHA-256 一致。私聊图片摘要已显示单色 Material 图标。在系统选择器中使用工程自带图片，确认无额外图片文字、可打开全屏预览、返回保留首页草稿。初次真机测试发现重启恢复异常，草稿数据库改为与阅读位置相同的规范目录路径。移除临时诊断后，用交付版重新选图，删除临时来源、终止进程再冷启动，确认首页保留草稿，重进聊天已恢复图片且可发送。最后点 × 移除测试草稿并复核会话列表。
- 仍需验证真实服务下的发送失败及红色按钮重试、锁定录音后预览和发送、视频草稿、相机权限、不同输入法及长列表快速返回。音视频通话暂不实现。
