# 涟音 Android 客户端

最低支持 Android 7.0（API 24）。应用、虚拟页面、通用列表和 C++ 核心分为四个模块。双账号演示支持文字、表情、图片、语音、圆形视频、逐条已读、消息删除、昵称和头像编辑。Windows CLI 也可发送、接收和保存附件。

## Release 构建和签名

从工程根目录按 [原生依赖说明](../Client_Android/lib_core/README.md) 恢复四种 ABI 的依赖。已恢复过 ARM64 的开发机也需要再执行一次恢复脚本。Android Studio 与命令行默认读取仓库根目录的 `.local/native-deps/`，该目录不随 Git 同步。本轮使用 JDK 17，JDK 21 也已用于此前的构建。请配置 `ANDROID_HOME` 或本机 `local.properties` 中的 SDK 路径。SDK 37、NDK 28.2.13676358 和 CMake 3.22.1 均须已安装。

```powershell
Set-Location -LiteralPath Client_Android
.\gradlew.bat --console=plain --max-workers=4 :app:assembleRelease
```

[gradle.properties](../Client_Android/gradle.properties) 为 app 和 lib_core 统一指定 `armeabi-v7a,arm64-v8a,x86,x86_64`，默认合成一个兼容包。命令行只调试单架构时可指定 `-PrippleAbi=arm64-v8a`，正式归档时使用默认值。默认 Release 产物位于 `Client_Android/app/build/outputs/apk/release/app-release.apk`。Debug 和 Release 在 [app/build.gradle.kts](../Client_Android/app/build.gradle.kts) 中共用 `publicSigning`，指向 [Reader 的公开测试签名](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/signing/roy_pub.jks) 文件 `Client_Android/signing/roy_pub.jks`。两个构建类型的应用 ID 相同。更改签名配置后需重新生成 APK，旧的默认 Debug 签名包不会自动更新。该身份可以由任何人复用，不能单独证明安装包来源。切勿用它签发私有版本或服务端证书。

Release 启用 R8 混淆、代码优化和资源压缩。应用 [proguard-rules.pro](../Client_Android/app/proguard-rules.pro) 保留堆栈位置，[lib_core 的消费规则](../Client_Android/lib_core/consumer-rules.pro) 保留 JNI 导出名和由 C++ 查找的构造函数。虚拟 Activity 通过代码创建，允许混淆。每次构建后将 `app/build/outputs/mapping/release/mapping.txt` 与对应 APK 摘要配对保管，后续堆栈还原必须使用同一构建的映射。不要将映射打入分发包。

[Release 检查脚本](../Client_Android/tools/check_release.py) 读取构建好的 APK 和映射，默认核对每个原生库的四种 ELF 架构、各 ABI 的 JNI 导出与 DEX 是否一致，以及 R8 混淆、构造函数、回调、两个公开 CA 和表情包的存储方式。单架构调试包可给检查脚本加 `--abi arm64-v8a`。上述构建完成后在同一个 PowerShell 目录下执行。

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

## 当前入口与帮助中心

Android 应用的 namespace 和 applicationId 均为 `com.roy.android.ripple`。当前 [LauncherActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/LauncherActivity.kt) 承载 VirtualActivity 页面栈。全新安装时自动生成设备 UUID，登录页默认选择演示账号 Alice，也可选择 Bob。点「使用邮箱登录」切到独立邮箱服务，点「使用演示账号」切回演示服务。两个[内置入口](#调试入口与会话边界)均无需手动导入证书。已有会话时沿用原连接配置，直接进入会话列表。

使用默认演示服务器时，选 Alice 或 Bob，点「获取验证码」后在 75 秒内输入固定演示码，无需管理员开接收窗口。见 [跨端联调](Connection.md)。演示登录采用两步表单。申请成功后展示演示账号，单一原生数字输入框绘制六格掩码，保留粘贴和删除。返回取消本次验证并保留当前账号的冷却时间。离开演示登录页时清空输入，旋转重建时可在当前进程内恢复。

[ActivityLayout](../Client_Android/lib_ktv/src/main/java/lib/roy/android/ktv/widget/ActivityLayout.kt) 的 `activities` 按顺序持有 VirtualActivity 和对应 View，`currentActivity` 指向栈顶。通用尺寸换算由 [utils/Dimensions.kt](../Client_Android/app/src/main/java/com/roy/android/ripple/utils/Dimensions.kt) 提供。`routes` 从栈底到栈顶提取标识，供宿主保存状态、系统重建和主题切换使用。所有标识、参数生成和解析集中在 [RippleRoutes](../Client_Android/app/src/main/java/com/roy/android/ripple/RippleRoutes.kt)。`LauncherActivity` 依次恢复，遇到无法重建的 Activity 时停止，防止子界面脱离所依赖的上一级。例如 `dialogs → chat → profile/1002` 表示由会话列表进入私聊，再查看用户资料。恢复时检查登录状态和目标数据。单独的调试或群资料标识不能恢复调试权限或群成员身份。

普通页面切换默认使用 220 毫秒的渐变与水平平移。新页面从右侧约一成页宽的位置淡入并移到原位，返回时当前页向右移出同样距离并淡出，上一页在原位淡入。从右到左的布局反转方向。系统返回和顶部栏返回共用退栈逻辑。首次显示、恢复页面栈和切换主题时不播放默认转场。明确指定的共享元素、自下而上等特殊动画优先，宿主可在 `onActivityChanged` 中返回 `true` 接管转场。

应用图标已选定 05 号方案，采用紫色渐变底、白色对话气泡和三条浅紫色声波。[普通图标](../Client_Android/app/src/main/res/mipmap-anydpi/ic_ripple.xml) 与 [自适应图标](../Client_Android/app/src/main/res/mipmap-anydpi-v26/ic_ripple.xml) 共用矢量资源，系统单色主题通过气泡的三处镂空呈现声波。图标配色独立于应用内主题。

1. 切换至自建服务器时，在登录页的版本号上 1.2 秒内连点 5 次，输入六位调试密码进入 [DebugActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/debug/DebugActivity.kt)。输入 IPv4 和端口，从系统文件选择器导入单张 PEM 格式的 CA 证书，核对指纹后测试连接，再点击「保存」。只需在涟音内选择服务端窗口提示的公开 `ca.pem`，无需安装系统证书。源码根目录和解压目录的启动脚本各自生成 CA，必须与实际运行的服务端对应。参数和设备 UUID 在本机保存。测试在工作线程中调用 [RippleCore](../Client_Android/lib_core/src/main/java/com/roy/android/ripple/core/RippleCore.java)，不发送登录凭证。参阅 [联调步骤](Connection.md) 与 [原生依赖](../Client_Android/lib_core/README.md)。
2. 由登录页右上角的齿轮，或会话列表左上角的三横菜单进入 [系统设置](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/SettingsActivity.kt)，选择语言或帮助中心。使用 `lib_ktv` 虚拟页面栈，`SettingsAdapter` 基于 `lib_common` 的 BaseListAdapter。
3. [HelpCenter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/HelpCenter.kt) 只保存资源 ID，HelpPresenter 按顺序输出八组问答。帮助内容描述最终产品规则。演示版支持双账号私聊和本地加密缓存，邮箱账号支持联系人申请和[群聊](Groups.md)，好友间私聊待接入。
4. 系统设置的语言选项依次为跟随系统、英语、简体中文、繁体中文、日语、韩语。按 Reader 的应用语言切换方式更新语言，跟随系统时清除应用覆盖项。切换后重新绑定设置项和已打开的帮助内容。英语使用默认 [strings.xml](../Client_Android/app/src/main/res/values/strings.xml)，其余资源目录为 `values-zh-rCN`、`values-zh-rTW`、`values-ja`、`values-ko`。所有可见文案和无障碍说明均使用字符串资源。

## 调试入口与会话边界

每份内置公开 CA 仅在 IP 和端口均与[预设地址](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/connection/ServerAddresses.kt)匹配时生效。

| 登录方式 | 服务器 | 内置公开 CA |
| --- | --- | --- |
| 演示账号 | `139.155.144.91:7443` | [demo_ca.crt](../Client_Android/app/src/main/res/raw/demo_ca.crt) |
| 邮箱登录 | `139.155.144.91:7444` | [email_ca.crt](../Client_Android/app/src/main/res/raw/email_ca.crt) |

使用自定义地址或手动导入 CA 后，切换登录方式会保留原地址和证书。自定义地址须先导入 CA 才能测试、保存或连接。手动导入的 CA 优先，TLS 校验失败时不会换用其他 CA 或服务器重试。应用更新保留已有设置和设备 UUID。

Debug 和 Release 都提供相同入口。未登录时点按登录页的版本号，登录后点按侧栏底部版本号。同一入口最近 5 次点按的时间跨度不超过 1,200 毫秒时弹出密码框，触发后清空计数。弹窗获得焦点后主动调起数字键盘。输入六位固定调试密码后，工作线程通过 JNI 调用 [C++ 校验](../Client_Android/lib_core/src/main/cpp/debug_password.cpp)。输入错误会清空密码并再次调起键盘。弹窗提供「取消」和「验证」。点击「取消」会结束本次请求、清空输入并关闭弹窗。即使原生校验稍后才返回，也不会再进入调试页。返回键可收起键盘，返回键和点击弹窗外都不会关闭弹窗。应用进入后台时会清空输入并中止校验，回到同一入口或重建窗口时重新显示空密码框。切换到其他界面会结束请求。

本机调试密码保存在 Git 忽略的 `.local/debug-password.txt` 中。按项目要求，[DebugActivity.kt](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/debug/DebugActivity.kt) 类上方的注释也记录当前调试密码，源码读者可见。常规构建只需[校验数据头文件](../Client_Android/lib_core/src/main/cpp/debug_password_data.h)，不会读取密码文件或重新生成密码。如需更换，先在该本机文件写入六位半角数字，保留开头的零，再于仓库根目录运行 `python -B tools/set_debug_password.py`，同步修改或移除旧注释后重新构建 APK。脚本每次生成 16 字节随机盐，更新 600,000 次 PBKDF2-HMAC-SHA256 的派生值。旧安装包仍使用原密码。

调试页沿用 VirtualActivity 和全局 Actionbar。已登录时可临时编辑 IPv4 和端口。点击「测试连接」时，应用按上述规则选择目标地址的 CA，生成临时设备 UUID，建立独立探测连接，不带入原设备标识或登录凭据。「测试连接」不写入配置。「保存」校验地址、端口和 CA 配置，不依赖探测结果。未登录时立即启用保存的地址。已登录时新地址单独保存，原生弹窗提供「稍后」和「退出」。选择「稍后」或关闭弹窗后继续使用原连接，重启仍保持原连接。确认「退出」或以后通过侧栏退出登录时，清除旧会话，再启用新地址。重新保存当前生效的地址可撤销待切换的地址。更换 CA 需退出登录。连点边界可用 `:app:testDebugUnitTest` 运行[本地测试](../Client_Android/app/src/test/java/com/roy/android/ripple/modules/debug/DebugTapCounterTest.kt)。真机验证范围见[交接记录](Handoff.md#检查记录)。

## 共用资料页

点击侧栏头像查看和编辑本人资料，点击私聊顶部栏头像查看对方资料。两处都把用户 ID 传给 [ProfileActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/profile/ProfileActivity.kt)。页面沿用 VirtualActivity 栈和全局 Actionbar，重建时从 `profile/<用户 ID>` 恢复。

- 点击侧栏头像时，侧栏关闭，本人资料页和其他侧栏菜单项一样使用普通页面转场。头像与可编辑账号的相机按钮随页面一起显示。返回会话列表时侧栏保持关闭，再次打开时显示最新头像和昵称，保留同一账号的列表滚动位置。
- 从私聊进入时，[ProfileTransition](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/ProfileTransition.kt) 以用户 ID 匹配聊天顶部栏和资料页的头像，保留 280 毫秒双向共享元素动画，昵称留在各自界面。资料头像已滚出视口时跳过共享动画。群成员入口不触发该过渡。

- 本人资料页可复制用户 ID。连接支持资料编辑的新演示服务后，可修改昵称、更换或移除头像。昵称去除首尾空白后为 1–32 个 Unicode 码点，拒绝控制字符和双向文本控制符。查看他人资料时没有编辑入口。
- 更换头像使用系统图片选择器。读取上限为 16 MiB，校正方向并移除原始 EXIF 信息，取中心正方形生成 512 × 512 的 JPEG，最大 1 MiB。确认圆形预览后上传。移除头像需要再次确认。
- [ProfileSync](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/profile/ProfileSync.kt) 在同一条已认证连接上更新资料，遇到临时网络故障保留操作 ID 重试。进入资料页时刷新目标，重连及前台定期同步时刷新本人和演示对方。头像文件 ID 没变时复用内存中的图片，退出登录后清空。侧栏、会话搜索、列表、聊天顶部栏和资料页使用服务端昵称，登录选项仍是 Alice 和 Bob。
- 资料和头像不在本机持久化。离线冷启动先显示默认昵称和占位头像。邮箱账号尚未接入双账号演示资料编辑，本人默认显示 `Ripple <用户 ID>`。

## 会话资料入口

聊天页点击顶部栏头像进入详情。私聊按对方 ID 打开 ProfileActivity。群聊通过 [ChatTarget.Group](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatTarget.kt) 传递群 ID、名称及当前账号的 [GroupRepository](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupRepository.kt)，打开 [GroupDetailActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupDetailActivity.kt)。[GroupSync](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/GroupSync.kt) 按登录账号管理群与群内草稿。点击群头像查看群介绍、群号和成员，成员可设置个人免打扰或退出，群主可解散群，退出和解散需弹窗确认。首版仅支持自由加入。群消息复用多行输入、表情和文本选择，隐藏附件、录制、回执与删除入口。点「加载更早的消息」按 40 条向前读取。详见[群聊](Groups.md)。

## 聊天输入与附件

[ChatComposer](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatComposer.kt) 的输入框初始最小高度 40 dp，随内容增高至 5 行，之后在框内滚动。回车换行，右侧发送按钮提交。Windows 粘贴的 CRLF 在发送前统一为 LF，保留首尾换行和段间空行。单条文本上限为 4096 个 UTF-8 字节，不允许纯空白或其他控制字符。单个附件上限 16 MiB。

键盘和 [Telegram 离线表情面板](Emoji.md) 共用输入栏下方的一块区域。[ChatKeyboard](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatKeyboard.kt) 从 IME 底部插入量扣除导航栏等系统留白，按屏幕方向、可用宽度和密度把高度保存在应用私有 SharedPreferences。首次使用原有屏幕高度的 36%，限制在 144–320 dp。换面板时保留原有高度，输入法实际高度有变化时用动画过渡。输入框、消息气泡和会话摘要共用 Unicode 映射。

录音和圆形视频共用自定义 [RecordModeDrawable](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/RecordModeDrawable.kt)。内置图标为 24 dp，按钮保留 48 dp 触控区域，按下显示无边框波纹。

- 回形针只打开系统图片选择器，不申请全盘存储权限。图片按最长边不超过 2048 像素采样，校正 EXIF 方向，去除原始元数据并编码为 JPEG。透明背景铺白色，动态图仅保留静态画面。预览后点发送，保留原有文字草稿。
- 输入为空时轻点右侧按钮切换语音和视频，按住开始录制。语音需要麦克风权限，视频还需要相机权限。首次授权后要重新按住。录制不足半秒会丢弃。在线时松手即发送，离线时保留待确认的附件。
- [录制手势](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/HoldToRecord.kt) 支持左滑取消、上滑锁定。锁定后松手继续录制，可直接发送、取消或点停止后预览。返回、窗口失焦或离开页面均取消正在进行的录制。计时从录制就绪开始。
- 语音使用单声道 AAC，封装为 M4A，最长 5 分钟。[视频](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/RoundVideoRecorder.kt) 使用 CameraX，最长 60 秒，优先前置镜头，按硬件能力提供切换镜头和补光。预览和播放采用圆形裁剪，保存的标准 MP4 可能包含圆外画面。应用与 `lib_core` 使用相同的 `rippleAbi`，默认将 armeabi-v7a、arm64-v8a、x86、x86_64 打入同一个 APK。
- 点按图片或圆形视频时，[ChatMediaPreview](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatMediaPreview.kt) 从气泡内的缩略图或视频封面展开，过渡时长 280 毫秒。大图按比例完整显示，支持双指放大至 4 倍及拖动。视频封面在首帧开始渲染时让位给圆形播放器。语音点按播放或停止。
- 点按预览或返回时按消息 ID 重新查找气泡，目标仍可见时收回原处。消息被删除、页面退出或目标已离屏时直接清理预览。预览期间暂停可见已读判定和新消息自动跟随，列表项解绑会取消缩略图加载。

[ChatPresenter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatPresenter.kt) 在同一条已鉴权的 TLS 连接上串行处理收发、回执、删除、资料和下载。历史只存附件引用。列表可见时下载图片和视频并提取缩略图，音频在点按播放后下载。进程退出会丢失尚未完成的本地发送、已读上报和资料编辑任务，已写入加密缓存的删除任务可恢复。上传和下载见 [原生传输](../Client_Android/lib_core/README.md) 和 [演示服务限制](../Server/README.md)。

## 私聊已读、未读和删除

交互参考 [Telegram Android 的 ChatActivity](https://github.com/TelegramMessenger/Telegram-Android/blob/master/TMessagesProj/src/main/java/org/telegram/ui/ChatActivity.java)。当前演示在发出的消息时间旁以单勾表示服务端已保存，双勾表示对方已读。会话列表只统计对方发来、仍可见且未读的消息，超过 99 条显示「99+」，无障碍说明提供实际数量。旧服务端未声明消息事件能力时隐藏未读角标，删除操作提示需要升级。

[VisibleMessages](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/VisibleMessages.kt) 仅在私聊处于前台、窗口有焦点、列表静止且没有被预览或录制界面遮挡时检查实际可见的气泡。至少展示气泡和列表两者较小高度的一半，稳定 250 毫秒后再核对。图片和视频需已显示缩略图。切换页面、返回手势、失焦或进入后台时停止判定。滚动经过、预加载以及只看到日期分隔符都不会触发已读。每次只提交实际看到的消息 ID，每批最多 256 条，同步游标不参与未读数计算。

长按消息正文可拖动系统选区手柄，复制选中的文字或全选。选区菜单的「删除消息」针对整条消息，仍需二次确认。长按文字气泡留白可复制原文或删除，长按图片、语音或圆形视频可删除。默认只删除当前账号的服务器副本，其他设备下次同步时移除。本人发送的私聊消息可勾选「同时为对方删除」，默认不勾选。对方自行保存的文件或截图不受影响。

删除任务先连同操作 ID 和范围写入加密 SQLite，写入成功后在本机隐藏。网络恢复后用相同操作 ID 重试，待服务器同步事件确认再移除记录。服务端明确拒绝时恢复显示并提示。删除同步同时更新摘要、计数和日期分隔符，取消对应下载、播放和预览，清理缩略图。

## 启动与重新登录

演示登录使用服务端验证码。自建服务器默认显示邮箱登录，点击「使用演示账号」可切换到 Alice 和 Bob。登录方式需要与服务端模式匹配。连接启用[邮箱登录](Email.md)的服务器后，登录页使用邮箱和密码。[RegisterActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/RegisterActivity.kt) 是独立的 VirtualActivity，要求确认两次密码，邮箱验证码只用于注册。成功后返回登录页一次性回填邮箱和密码，由用户点击登录。密码不写入页面栈或持久存储。重发倒计时采用服务端返回的等待时间；获取或验证邮箱验证码遇到传输故障时，沿用同一操作 ID 重连重试一次。同一账号可同时登录一台 Android 设备和一个 Windows CLI，同平台新登录替换旧会话。

登录与注册的邮箱、密码和确认密码使用 [LoginField](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/LoginField.kt) 的 MD2 描边样式。表单错误显示在对应字段下方，描边标红并聚焦。密码长度按 Unicode 码点计数。更正后移除错误，保留密码可见性开关。验证码错误由六格描边和下方文字共同提示。

注册与演示登录共用 [LoginCodeInput](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/LoginCodeInput.kt)。六格按可用宽度居中，预留焦点描边。输入或粘贴到六位时收起键盘，提交仍由用户确认。旋转时，宿主保留原登录请求和倒计时，另用 [LoginDraft](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/LoginDraft.kt) 暂存密码、确认密码和已输入的数字。仅恢复到同一服务、账号和表单，验证码还要求同一次验证。恢复或丢弃后擦除临时字符数组。密码与验证码不进入 Bundle、路由或磁盘，进程被回收后需重填。

已登录用户再次启动时，根据本机账号标记，直接显示 `DialogListActivity`。不等待网络确认，不先闪现登录页。后台按 [账号协议](../Protocol/ripple/v1/auth.proto) 恢复会话。

控制器与宿主的职责见 [安全与会话恢复](Security.md)。[C++ 测试入口](../Client_Android/lib_core/src/test/cpp/session_controller_test.cpp) 为 `ripple::test::check_session_controller()`。后续测试目标需要包含 `lib_core/src/main/cpp`，并链接控制器实现。目前仅提供源码。

1. 静默调用 `ResumeSession`。只有服务器明确拒绝当前凭证，才用刷新凭证调用 `RefreshSession`。成功后更新本机加密会话信息并继续同步。
2. 任一步遇到网络断开、超时、TLS 握手失败或服务器暂时不可用（包括 5xx）时，保留主界面和加密缓存，按退避策略重试。不得绕过 TLS 校验。
3. 只有刷新重试后服务器仍明确给出不可恢复的凭证拒绝，或用户确认退出登录（`Logout`），才返回登录页。侧栏「退出登录」使用 Android 原生确认框，取消、按返回键或点按框外均保留会话，确认后无需等网络恢复。主页按返回键离开应用不触发退出登录。

## 界面与交互约定

采用 Material Design 2、MVP、纯 Kotlin 布局和 [Reader](https://github.com/iqosjay/Reader) 的 VirtualActivity 机制。这是本工程对全局 Android MVVM 和 DataBinding 规则的特例。`app` 定义泛型 `BaseActivity<P>`，其中 `P` 为 Presenter，最终继承 `VirtualActivity`。`VirtualActivity`、`BaseActivity<P>`、`BaseSettingsActivity<P>` 的构造函数均无参数。具体 Activity 实现 `route`、`presenter` 和 `titleRes` 抽象属性，基类在挂载时读取这些属性。所有原生列表均使用 [RecyclerListView](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/RecyclerListView.kt)，适配器独立成文件。

列表参考 [Reader](https://github.com/iqosjay/Reader/tree/0bd63052d9a71c695546ddfce57eac286648c827/lib_common/src/main/java/com/roy/android/reader/common/widgets) 的做法，挂载时观察适配器，切换适配器或脱离窗口时解除旧观察。空列表使用 [EmptyView](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/EmptyView.kt) 显示图标、说明和可选提示。占位图不占用列表位置，也不参与已读统计。无会话、搜索无结果、联系人为空和私聊暂无消息各有对应的插图或图标。键盘弹出时优先保留文本。连接中和表情分类条等非内容区域按需关闭占位。

默认采用 Reader 白色主题，主色 #FFFFFF，前景 #000000，页面背景 #FAF9F6，操作色 #DD2C00。初始明暗模式跟随系统。窗口只创建一个 [Actionbar](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/Actionbar.kt)，操作区高 56 dp。导航和操作图标为 24 dp，四周各留 8 dp，圆形遮罩将波纹限制在直径 40 dp 内，触控区域为 48 × 48 dp。状态栏与 Actionbar 在同一容器内，同色无分界，4 dp 阴影只投到容器下方。DrawerLayout 只包裹下方的页面区域，左右和底部安全距离由外层统一处理。虚拟页面只提供 ActionbarState，标题、操作和图标由当前页面决定，系统栏图标根据主色明暗调整。搜索的圆形展开、收起与颜色过渡仅影响 56 dp 操作区，状态栏继续使用主题主色。

会话列表未连接且没有错误提示时，顶部栏单行标题显示本地化的「正在连接…」，列表上方不留提示行。其余状态和主题预览显示「Ripple」，不显示登录账号副标题。应用图标下的名称仍按语言本地化。会话列表左上角的三横菜单开关侧栏。箭头形变和右侧搜索按钮淡出跟随抽屉实际滑动比例，搜索展开时锁定抽屉。搜索按昵称、群名称和对应 ID 过滤会话。主会话列表按会话类型与 ID 定位选中行，打开聊天和返回时头像在列表与顶部栏间双向移动 280 毫秒。目标行不可用时回退到普通转场。联系人列表先进入资料页。用户头像按圆形展示，没有照片时显示昵称首字符。

主页右下角的 [FloatingMenu](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/FloatingMenu.kt) 参考 Reader。点击加号旋转 135 度，遮罩上展开「扫一扫」「联系人」「群聊」三项。动作容器覆盖整个列表，底部预留主按钮及间距。可用高度不足 344 dp 且宽度至少 288 dp 时，三项横向排列。子按钮沿主按钮中心展开，放大到 1.2 倍后回到原尺寸，收起时直接缩至加号下方，反向操作从当前尺寸和位置继续。点遮罩、按返回键收起，搜索时隐藏。

「联系人」沿用主界面右侧搜索按钮和展开动画。输入对方的公开用户 ID 后，按键盘搜索或回车收起键盘并查询。输入过程中不联网查询。已发送的申请显示等待状态，收到的申请可从侧栏「陌生人」处理，尚未添加的用户右侧显示圆形添加按钮。邮箱服务已接入 [FindUser](../Protocol/ripple/v1/user.proto)，演示双账号仍是预设联系人。

「扫一扫」进入 [ScanActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/scan/ScanActivity.kt)，仅请求相机权限。取景区沿用 MFA 的遮罩、四角、渐变扫描线、提示和手电筒，顶栏可从相册选图识别。CameraX 将亮度帧交给本机 ZXing Core，退出时释放本页绑定。侧栏头像 → 本人资料 → 我的二维码，或群聊头像 → 群资料 → 右上角二维码，均打开 [QRCodeActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/scan/QRCodeActivity.kt)。个人码打开用户查询，点添加图标才会发送申请。群码预填群号，点加入才会提交，已有成员直接打开群聊。

[RippleCode](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/scan/RippleCode.kt) 仅接受 `ripple://v1/<服务标识>/<user 或 group>/<正整数 ID>`。服务标识取当前生效的 `IP:端口` 的 SHA-256 前 10 字节，按小写十六进制编码。用不同地址访问同一服务也会被区分。码中不含邮箱、会话或密钥。二维码不授予权限，不触发外部链接，用户查询和入群仍由服务器校验。

「群聊」进入 [GroupCreateActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupCreateActivity.kt)，沿用全局 Actionbar，路由为 `dialogs → group/create`。页面包含带相机入口的圆形头像、群名称、多行选填介绍、长度提示及创建按钮。可切换到按号加入，返回时恢复输入。[GroupCreatePresenter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupCreatePresenter.kt) 跟随当前账号，保留尚未提交的草稿和待确认操作。选图复用系统文档选择器，后台处理图像，页面停止时取消解码。建群成功后关闭表单并打开目标群。

会话列表、群聊和私聊页共用 [ChatNotice](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatNotice.kt)。私聊仍在提示行显示连接进度。主界面进入无错误的连接中状态时立即收起旧的错误行，不改变已有的网络重试策略。布局完成后，断网提示在 220 ms 内从顶部展开并淡入，恢复连接时收起淡出。外层高度随动画逐帧变化，列表同步让出或收回空间。内部文字和重试按钮按完整高度测量。网络状态快速反转时从当前高度和透明度继续，页面停止时结束动画。

侧栏「关于」打开 [AboutActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/AboutActivity.kt)，顶部显示应用名与版本，列表提供完整邮箱、项目地址及开源许可入口。侧栏或关于页均可打开 [LicensesActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/LicensesActivity.kt)。两页经 [BaseSettingsActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/BaseSettingsActivity.kt) 继承 `BaseActivity`，复用虚拟页面栈、全局 Actionbar 和设置列表，支持按原路径返回和重建。

点击任一组件后进入 [LicenseDetailActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/LicenseDetailActivity.kt)。[许可清单](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/LicenseNotice.kt) 按稳定组件标识关联包含 ZXing 在内的 11 项离线许可，标题为许可名，副标题为组件名。正文可滚动、选择、复制。详情只从许可列表恢复，不把保存的路由当成文件路径。邮箱和 GitHub 联系入口沿用原行为。

正文取自工程根目录的 LICENSE、随包的 Telegram 表情 NOTICE 和 LICENSE、Abseil 的 Apache 2.0 全文、Protobuf 及 utf8_range 的 LICENSE、SQLite 源文件的版权声明。升级组件时同步核对 [正文资源](../Client_Android/app/src/main/assets/licenses/)。

侧栏的「应用主题」打开独立 [ThemeActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/ThemeActivity.kt)。支持 12 个预设、聊天预览和自定义主色与强调色，长按右上角日夜图标可选跟随系统、白天或夜晚。侧栏和主题页共用 [ThemeReveal](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/ThemeReveal.kt)，深色层从按钮向外铺开进入夜晚，收拢到按钮返回白天。圆形动画 420 ms，波纹与圆边错开 56 ms。旧画面仅暂存在内存，目标页面先在同一窗口完成布局，动画结束后清除覆盖层，保留侧栏状态、主题列表位置、全局顶部栏和聊天连接。

[DayNightDrawable](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/DayNightDrawable.kt) 沿用 Reader 的 24 dp 绘制路径。月牙、圆面和八道光芒通过同一 `sunFraction` 在 240 ms 内变形。截图不含静态图标，覆盖层和实际按钮各持一个 Drawable，跟随同一动画进度，反向时插值同步反转。明暗外观相同的模式切换只保存偏好。

「+ → 联系人」与侧栏「联系人」使用 [ContactsActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ContactsActivity.kt)。从加号进入后，点右上角搜索图标输入对方 ID。演示账号已互为联系人，可按 ID 或列表项打开原私聊。邮箱账号向本服务的其他用户发起申请，对方从侧栏「陌生人」点击申请同意或拒绝。菜单和对应条目上的红色数字只统计本账号未查看的收到申请。进入「陌生人」标记为已查看，待处理状态不变。点击好友资料页底部「发送消息」进入私聊，可收发文字、载入历史、按可见消息标为已读、删除本账号副本或撤回自己的消息。邮箱私聊使用演示版的附件选择、按住录音、切换圆形视频、消息预览和播放控件。下载和发送均绑定最初的好友及会话，切换好友时不带入未发送的附件。私聊资料页的「发消息」返回已有会话，保留当前草稿和滚动位置。本人资料页提供头像编辑入口和可复制的用户 ID。

私聊使用浅暖色背景、圆角输入栏和紧凑气泡。气泡上下各留 6 dp 外边距，避免消息行的内边距裁掉阴影。短消息与时间同行，长消息和多行消息的时间另起一行，图片载入成功后将时间放在图上。语音条的波形图标用作媒体类型标识，不代表实际振幅。

下列为完整产品的交互目标。通话、入群审批和群已读回执仍待实现。

- **主界面**　`DialogListActivity` 仅显示会话列表。点击右上角搜索图标，沿用 Reader 搜索框的揭露动画并允许输入。加号按 Reader 的 `FloatingMenu` 展开「扫一扫」「联系人」「群聊」。扫码页参照 [MFA 扫描器](https://github.com/iqosjay/MFA/tree/8e48c547196de81aa92f824a37d73eab41006615/app/src/main/java/com/roy/android/mfa/scanner)，用 CameraX 和 ZXing 识别个人码和群码，沿用涟音的虚拟页面和 Kotlin 布局。
- **侧栏与主题**　DrawerLayout 顶部高 176dp，显示头像、昵称和 ID，右上角提供日夜切换。底部分组列出应用主题、联系人、系统设置、关于、开源许可。直接复用 Reader 的 [主题页面和揭露动画](https://github.com/iqosjay/Reader/tree/0bd63052d9a71c695546ddfce57eac286648c827/app/src/main/java/com/roy/android/reader/modules/theme)，日夜切换与主题设置共用同一揭露效果。关于页面中 [开发者邮箱](mailto:iqosjay@gmail.com) 和 [项目地址](https://github.com/iqosjay/Ripple) 均显示完整地址，点击分别打开邮件应用和浏览器。
- **会话**　通过好友申请后才能私聊或发起一对一音视频通话。`ChatActivity` 的聊天交互参考 Telegram。支持文本、Unicode 表情、图片、语音、文件、系统事件、通话记录和 @ 提及。Android 文本选择位置按 UTF-16 计，发送和显示提及时分别转换为协议的 UTF-8 字节范围和界面的 UTF-16 范围。
- **群聊**　支持直接加入或申请加入、同意或拒绝申请、退出及解散。仅展示本人在群期间的消息，重新加入不补齐离群期间的消息。个人静音不改变未读数。群聊中只有消息作者能查看该条消息的已读人数和名单。

## 邮箱登录与缓存

切换登录方式或服务器会清除先前的验证请求。正式账号由服务端分配 ID，空账号不展示演示对话。公网邮件投递已验证，用户已在手机上完成注册。新版的登录恢复仍需真机复测。详见 [邮箱验证](Email.md)。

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

服务器持续保存消息、媒体、文件和回执，离线消息不自动过期。新设备不依赖旧设备即可恢复账号有权访问的完整历史。删除范围以用户确认的选项为准。历史拉取、事件重放、重新登录和附件下载都要遵守服务端的可见性限制。详见[同步与删除](Synchronization.md)。

`lib_core` 使用 C++17、TCP Socket 和 epoll 边沿触发。TLS 1.3 保护自研 RPC 与 Protobuf 数据，使用 AES-256-GCM。4 字节大端长度只计算后续正文。服务器可以读取消息内容，帮助页面应如实说明未提供端到端加密。音视频通话采用 FFmpeg 和 Google WebRTC。JNI 桥接类使用 Java，Protobuf C++、SQLite 及其他原生依赖统一链接到 `libripple.so`。

本地使用 SQLite 官方源码，沿用 Reader 的 [Java 数据库接口](https://github.com/iqosjay/Reader/tree/0bd63052d9a71c695546ddfce57eac286648c827/lib_common/src/main/java/com/roy/android/reader/common/sqlite) 和 [JNI 实现](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/lib_common/src/main/cpp/jni_sqlite.cpp)。连接和语句仅由所属数据库线程操作。适配包名时同步更新 JNI 导出符号与异常类路径。敏感内容用 AES-GCM 加密后再绑定 BLOB，读取时校验并解密。这只保护已加密的字段。不得保留明文备份或把消息原文写入搜索索引、日志和未加密缓存。

## 2026-12-24 至 25 日构建与验证

2026-12-25 17:00 联系人搜索、二维码与描边表单版已覆盖安装到 PJX110。手机 APK 摘要与 16:55 归档一致，应用 ID 和首次安装时间均未改变。93 项宿主测试通过。已核对签名、16 KiB ZIP 对齐、R8 重命名的 366 个类，以及四种 ABI 各 3 个 ELF 库和 62 个 JNI 导出。本次在手机上只核验安装结果。

Android 15 模拟器通过本机 TLS 和隔离 MySQL 验证了注册表单的红色提示与旋转恢复、回车收键盘后经 JNI 查询 ID、拒绝本人 ID 和点击圆形按钮只产生一次申请。已检查搜索动画不覆盖状态栏、横屏窄高度下的加号菜单和旋转后保留扫码目标。已解码实际页面显示的个人码与群码。CameraX 绑定后模拟输入解码结果，分别验证进入用户结果页、确认后加入群聊。尚未实测两台真机通过摄像头互扫。

2026-12-25 16:12 登录和注册修复版已保留数据安装到 PJX110。91 项宿主测试通过。Android 15 模拟器和 PJX110 运行同签名 Debug 仪器测试，使用临时验证状态，未触发网络发信或注册。邮箱、登录密码、两个内容不同的注册密码框、三位和六位输入均按预期跨横竖屏恢复。竖屏输入框宽 912 px，首位和末位分别获得焦点时，两侧各留有 3 至 4 px 的空白。横屏居中。输入五位键盘仍可见，第六位或一次粘贴六位后收起，未自动提交。真机已移除测试包，最终 Release 核对签名、摘要并实际启动至注册页。

2026-12-25 15:39 独立建群版四架构 Release 已保留数据覆盖安装至 PJX110，设备包 SHA-256 与归档一致。87 项宿主测试通过，包含路由、输入边界、断线重试、按需取图和失去群权限后的清理。已检查签名、R8、JNI 和 16 KiB ZIP 对齐。未在手机操作表单或选择照片，云端验证范围见[部署记录](HostedDemo.md#服务和维护)。

2026-12-25 15:08 构建四架构 Release 并保留数据覆盖安装至 PJX110，核对安装前后签名、首次安装时间和安装后 APK 摘要。80 项宿主测试通过，无跳过。三种原生库均包含四种架构，每种架构的 62 个 JNI 导出都与混淆后的 DEX 匹配。此轮未启动应用检查登录和加号动画。

此前 ARM64 的 `:app:assembleDebug` 与 `:app:testDebugUnitTest` 通过，生成 `Client_Android/app/build/outputs/apk/debug/app-debug.apk`。该次构建包括单行「Ripple」标题、断网提示动画、私聊删除和回执以及个人资料编辑。62 项本机测试全部通过，无跳过，包含 10 项 SQLite JNI 用例、5 项[消息操作与可见区域用例](../Client_Android/app/src/test/java/com/roy/android/ripple/modules/chat/MessageActionsTest.kt)和 2 项[资料编辑校验](../Client_Android/app/src/test/java/com/roy/android/ripple/modules/profile/ProfileSyncTest.kt)。五种语言的聊天和资料资源键一致。

2026-12-25 群聊版 Release 已覆盖安装到 PJX110 并核对归档哈希。尚未在此版本真机验证系统图片选择、软键盘、弹窗、手势、动画及实际滚动中的回执时机。

## 接入后的验收

- 在五种语言和跟随系统模式下离线打开帮助页，核对八组问答、五种状态及换行。切换语言和深浅主题后检查页面内容，放大字号后答案应完整可读。
- 分别验证首次登录、带缓存离线冷启动、静默恢复、凭证刷新成功、刷新遇到暂时故障、明确不可恢复的拒绝以及离线主动退出。临时断网或服务端故障不能跳转到登录页。
- 接收方断网时确认「已发送」可独立出现。恢复网络并落库后才显示「已送达」。跳读后一条消息时前一条保持未读。群内第三方不可查看其他成员所发消息的已读名单或人数。
- 在旧设备不可用、退出后重新入群、另一台设备离线期间删除等条件下核对恢复结果。分别确认仅本人删除与双方删除的范围，离线设备重连后历史和附件入口遵守对应的删除结果。
- 真机检查头像上传预览、移除、昵称编辑、日夜主题与头像过渡。打开资料页、图片或视频预览、快速滑动、取消返回手势后检查是否误报已读。
