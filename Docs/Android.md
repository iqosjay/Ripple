# 涟音 Android 客户端

最低支持 Android 7.0（API 24）。`app` 提供标准 Material Design 3 界面，`lib_ktv` 管理虚拟页面，`lib_common` 提供通用列表，`lib_core` 通过 Java 与 JNI 接入 [Rust 共享通信核心](../Client_Core/) 和本机 SQLite。正式邮箱账号支持私聊、群聊、媒体消息、资料编辑及会话恢复。

本次采用新的 **RL Layer 1** 基线，握手层号由共享核心读取生成的契约。Android 使用独立的 `ripple.rl1delivery.session` Keystore 别名和会话设置、`ripple.rl1delivery.login.prefill` 登录预填设置，以及 `noBackupFilesDir/rl1delivery/` 下的历史、附件缓存、草稿和投递目录。旧账号与本地记录不迁移。服务重置后请更新客户端并重新注册。手动选择的服务地址、CA 和设备 UUID 属于安装设置。

## Release 构建和签名

### Windows x64 开发机准备

配置 Gradle 使用的 JDK 17 或 21，并通过 `ANDROID_HOME` 或 `Client_Android/local.properties` 指定 SDK。安装 Android SDK 37、NDK 28.2.13676358 和 Rust stable。先确认当前终端及 Android Studio 能找到 `cargo`。缺少工具或目标标准库时，在仓库根目录按需执行下面的命令。首次获取 Rust 依赖时需要访问 Cargo 源。

```powershell
rustup target add armv7-linux-androideabi aarch64-linux-android i686-linux-android x86_64-linux-android
cargo install cargo-ndk --version 4.1.2 --locked
powershell.exe -NoProfile -File .\Client_Android\tools\restore_native_deps.ps1
```

[恢复脚本](../Client_Android/tools/restore_native_deps.ps1) 默认从仓库离线包中提取 SQLite 3.55.0 的 `sqlite3.c`、`sqlite3.h`。如需自行准备压缩包，使用 `-UseOfficialArchives` 和 `-ArchiveDirectory` 指定缓存目录，或用 `-Download` 下载缺失的官方压缩包。默认输出目录 `.local/native-deps/` 不随 Git 同步。自定义依赖目录时，建议在恢复和构建前统一设置绝对路径 `RIPPLE_NATIVE_DEPS`。详见[原生依赖快速恢复](../Client_Android/lib_core/README.md#原生依赖快速恢复)。

### 四架构打包

[lib_core 的 Gradle 任务](../Client_Android/lib_core/build.gradle.kts) 通过 `cargo ndk` 4.1.2 为各 ABI 指定最低版本 `-P 24`，构建 [ripple-android](../Client_Android/lib_core/rust/Cargo.toml)。Debug 使用 Cargo 的 dev 配置，Release 追加 `--release`。构建使用 `--locked` 和仓库根目录的 [Cargo.lock](../Cargo.lock)。[协议构建脚本](../Protocol/rust/build.rs) 调用 [RL 编译器](../Language/README.md)生成 Rust 类型。

| Android ABI | Rust 目标 |
| --- | --- |
| `armeabi-v7a` | `armv7-linux-androideabi` |
| `arm64-v8a` | `aarch64-linux-android` |
| `x86` | `i686-linux-android` |
| `x86_64` | `x86_64-linux-android` |

[Cargo 构建脚本](../Client_Android/lib_core/rust/build.rs) 用 `cc` 和 NDK 编译 SQLite 官方 C 源码。每个 ABI 由 Rust 直接生成一份 `libripple.so`，包含通信核心、会话状态机、调试密码校验和 SQLite JNI。输出位于 `Client_Android/lib_core/build/rust/<Rust 目标>/<debug 或 release>/libripple.so`。`buildDebugRippleNative` 和 `buildReleaseRippleNative` 只同步本次指定的 ABI，Android Gradle 插件通过 `jniLibs` 打入 APK。从仓库根目录运行以下命令即可打包。

```powershell
Set-Location -LiteralPath Client_Android
.\gradlew.bat --console=plain --max-workers=4 :app:assembleRelease
```

[gradle.properties](../Client_Android/gradle.properties) 为 app 和 lib_core 统一指定 `armeabi-v7a,arm64-v8a,x86,x86_64`。默认 Release 在 `Client_Android/app/build/outputs/apk/release/` 生成兼容包 `app-release.apk` 和四个独立的 `app-<ABI>-release.apk`。每个 APK 都包含完整应用，分架构包只保留所选架构的原生库。无需组合安装，所有原生库仍未压缩。默认命令行 Debug 只生成 `app-debug.apk`，Android Studio 指定设备时允许选择对应 ABI。显式指定 `-PrippleAbi=arm64-v8a` 可单独构建 ARM64，正式归档应使用默认值。

Debug 和 Release 在 [app/build.gradle.kts](../Client_Android/app/build.gradle.kts) 中共用 `publicSigning`，指向 [Reader 的公开测试签名](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/signing/roy_pub.jks) 文件 `Client_Android/signing/roy_pub.jks`。两个构建类型的应用 ID 相同。更改签名配置后需重新生成 APK，旧的默认 Debug 签名包不会自动更新。该身份可以由任何人复用，不能单独证明安装包来源。切勿用它签发私有版本或服务端证书。

Release 启用 R8 混淆、代码优化和资源压缩。应用 [proguard-rules.pro](../Client_Android/app/proguard-rules.pro) 保留堆栈位置，[lib_core 的消费规则](../Client_Android/lib_core/consumer-rules.pro) 保留 JNI 导出名、[Rust 应答转换](../Client_Android/lib_core/rust/src/projection.rs) 查找的构造函数与回调，以及 SQLite 异常构造函数。虚拟 Activity 通过代码创建，允许混淆。每次构建后将 `app/build/outputs/mapping/release/mapping.txt` 与对应 APK 摘要配对保管，后续堆栈还原必须使用同一构建的映射。不要将映射打入分发包。

在 `Client_Android` 目录运行 `py -3 -I -B tools/check_release.py --sources-only`，可单独核对 Java 与 Rust 源码的 JNI 导出名称、参数和返回类型，并逐个核对原生层实际调用的构造签名与 R8 保留规则，无需构建 APK。

修改 JNI 构造函数后，即使 DEX 里还能找到目标重载，也要明确保留 Rust 实际调用的签名。2026-12-29 真机曾在鉴权成功后的会话同步中触发消息构造空指针异常，界面表现为反复重连。Rust 可能传入 Java 调用路径中从未传过的空字节数组。回归时需使用混淆后的 Release，保留原会话冷启动，覆盖普通文本、无密钥提示、附件和通话记录。

完整的 [Release 检查脚本](../Client_Android/tools/check_release.py) 根据 `output-metadata.json` 核对五个 APK 的架构、包名、版本、签名证书、ZIP 和 64 位 ELF 加载段的 16 KiB 对齐、JNI 导出与 DEX、R8 混淆、构造函数和回调、内置邮箱服务公开 CA、表情包与原生库的存储方式。原生库包括 Ripple 自研的 `libripple.so`、WebRTC 和 CameraX。分架构包中的 DEX、资源和对应原生库须与兼容包一致。使用同一目录下的 SDK Build Tools，示例要求先设置 `ANDROID_HOME`。在 `Client_Android` 目录执行以下命令。

```powershell
$buildTools = Join-Path $env:ANDROID_HOME 'build-tools/37.0.0'
$nm = Join-Path $env:ANDROID_HOME 'ndk/28.2.13676358/toolchains/llvm/prebuilt/windows-x86_64/bin/llvm-nm.exe'
py -3 -I -B tools/check_release.py --dexdump "$buildTools/dexdump.exe" --nm $nm --stage
```

省略 `--stage` 时只检查。加上该参数会在所有检查通过后，将兼容包复制为 `Builds/Android/Ripple.apk`，其余四包复制为 `Builds/Android/Ripple-<ABI>.apk`。发布时同步[官网的下载大小与链接](Website.md)。显式指定单架构构建时仅用 `--abi arm64-v8a` 等参数检查，不可用于归档。

### 宿主数据库测试

在 Windows 仓库根目录使用 `cargo build --locked -p ripple-android --features host-sqlite` 构建宿主库。将 `RIPPLE_TEST_SQLITE_LIBRARY` 指向 `target/debug/ripple.dll` 的绝对路径后，再运行 Android 单元测试。完整命令和可选的 JNI、调试密码检查见[宿主回归测试](../Client_Android/lib_core/README.md#宿主回归测试)。

## 启动、语言和备份

[App](../Client_Android/app/src/main/java/com/roy/android/ripple/App.kt) 在 `onCreate()` 内加载一次 `libripple.so`。[Java 桥接类](../Client_Android/lib_core/src/main/java/com/roy/android/ripple/core/) 保留调用接口。通信、会话控制、调试密码校验与 SQLite 方法由 [Rust 适配器](../Client_Android/lib_core/rust/src/) 直接导出 [JNI 符号](../Client_Android/lib_core/README.md#jni-桥接)。宿主通过 [AndroidX 的返回分发器](https://developer.android.com/guide/navigation/custom-back/predictive-back-gesture) 处理返回，清单中不再手写 `enableOnBackInvokedCallback`。

应用沿用 AppCompat 的应用内语言切换和旧系统语言偏好保存。在 [Android Gradle 配置](../Client_Android/app/build.gradle.kts) 中开启[自动生成 LocaleConfig](https://developer.android.com/guide/topics/resources/app-languages)，通过 `localeFilters` 限定支持的语言，默认资源为英语。APK 的系统语言列表为英语、日语、韩语、简体中文、繁体中文。

**语言切换与宿主生命周期**

- [LanguageActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/LanguageActivity.kt) 是虚拟页。重复选择当前项只返回。更改语言时，[SettingsActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/SettingsActivity.kt) 先用目标配置的资源绑定隐藏的设置页，同步更新标题、返回说明、分类、列表及当前语言摘要，再启动返回动画。跟随系统时读取 `LocaleManagerCompat.getSystemLocales`。离开中的选择页保留原先语言。[VirtualActivity.finishThen](../Client_Android/lib_ktv/src/main/java/lib/roy/android/ktv/base/VirtualActivity.kt) 只在返回成功时等待实际页面动画结束，再将语言设置投递到下一轮主线程消息，避免系统资源切换提前打断第一帧。动画被中断或关闭时同样提交一次，不等待固定时长。[SettingsPresenter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/SettingsPresenter.kt) 调用 `AppCompatDelegate.setApplicationLocales` 并发布 `EventCenter.languagePreferenceChanged`。空语言列表表示跟随系统。
- [EventCenter](../Client_Android/app/src/main/java/com/roy/android/ripple/base/EventCenter.kt) 是进程内 Kotlin 单例。在主线程调用 `subscribe(owner, observer)` 订阅事件，调用 `broadcast()` 同步广播。订阅者可通过 `subscription.unsubscribe()` 主动取消订阅，宿主销毁时也会自动取消。广播过程中新增的订阅从下一次生效，已取消的订阅不会继续收到本次广播。事件只提示偏好改变，实际状态读取 AppCompat 和 Android 资源。登录状态、消息、草稿和会话数据仍由各自的 Presenter 与存储管理。
- [LauncherActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/LauncherActivity.kt) 通过 [`configChanges`](https://developer.android.com/guide/topics/manifest/activity-element#config) 自行处理 `locale`、`layoutDirection` 和 `screenLayout`。PJX110 首次切换时同时报告这三项，遗漏 `screenLayout` 会导致宿主重建，原机实测有 4 帧黑屏。设置事件与系统配置回调可能先后到达，宿主在页面转场结束后核对当前配置，回到前台时也会补查。只改偏好时刷新设置项和语言选择。有效语言列表或屏幕布局配置变化时沿用主题切换的 `remount()`，保留窗口和长连接，按路由重新创建虚拟页面、侧栏及顶栏，恢复可用的列表位置。页面 View 会更换，新增页面需核对临时状态保存。旋转等其他配置变化仍遵循系统默认处理。
- 参考 Telegram Android 的 [LocaleController](https://github.com/TelegramMessenger/Telegram-Android/blob/master/TMessagesProj/src/main/java/org/telegram/messenger/LocaleController.java#L1337-L1344)、[NotificationCenter](https://github.com/TelegramMessenger/Telegram-Android/blob/master/TMessagesProj/src/main/java/org/telegram/messenger/NotificationCenter.java#L426) 和 [LaunchActivity](https://github.com/TelegramMessenger/Telegram-Android/blob/master/TMessagesProj/src/main/java/org/telegram/ui/LaunchActivity.java#L7279-L7287)。涟音继续使用系统本地化资源，没有引入远程语言包和通用业务事件总线。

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
3. [HelpCenter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/HelpCenter.kt) 只保存资源 ID，HelpPresenter 按顺序输出九组问答。第二项说明换设备、退出后重新登录及恢复同一会话对旧消息可读性的影响。已接入好友申请、私聊和[群聊](Groups.md)。

Android 和 CLI 按客户端解密状态区分缺少密钥和消息无效，避免把普通聊天文字误认成系统提示。Android 使用字符串资源显示消息行、无障碍说明与会话摘要，提示不参与正文选择。首页快照和本地消息窗口记录状态及格式版本，旧缓存随同步重建。安装更新保留登录凭据和当前会话的密钥。
4. 系统设置的语言选项依次为跟随系统、English、简体中文、繁體中文、日本語、한국어。五种语言名称在默认资源中标为 `translatable="false"`，在语言列表与设置摘要里始终使用各自的原文。页面标题与跟随系统选项随当前语言翻译。按 Reader 的应用语言切换方式更新语言，跟随系统时清除应用覆盖项。切换后重新绑定设置项和已打开的帮助内容。英语使用默认 [strings.xml](../Client_Android/app/src/main/res/values/strings.xml)，其余资源目录为 `values-zh-rCN`、`values-zh-rTW`、`values-ja`、`values-ko`。所有可见文案和无障碍说明均使用字符串资源。

## 调试入口与会话边界

每份内置公开 CA 仅在 IP 和端口均与[预设地址](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/connection/ServerAddresses.kt)匹配时生效。

| 登录方式 | 服务器 | 内置公开 CA |
| --- | --- | --- |
| 邮箱登录 | `139.155.144.91:7444` | [email_ca.crt](../Client_Android/app/src/main/res/raw/email_ca.crt) |

自定义地址须先导入 CA 才能测试、保存或连接。手动导入的 CA 优先，TLS 校验失败时不会换用其他 CA 或服务器重试。应用更新保留已有设置和设备 UUID。

Debug 和 Release 都提供相同入口。未登录时点按登录页的版本号，登录后点按侧栏底部版本号。同一入口最近 5 次点按的时间跨度不超过 1,200 毫秒时弹出密码框，触发后清空计数。弹窗获得焦点后主动调起数字键盘。输入六位固定调试密码后，工作线程通过 JNI 调用 [Rust 校验](../Client_Android/lib_core/rust/src/debug_password.rs)。输入错误会清空密码并再次调起键盘。弹窗提供「取消」和「验证」。点击「取消」会结束本次请求、清空输入并关闭弹窗。即使原生校验稍后才返回，也不会再进入调试页。返回键可收起键盘，返回键和点击弹窗外都不会关闭弹窗。应用进入后台时会清空输入并中止校验，回到同一入口或重建窗口时重新显示空密码框。切换到其他界面会结束请求。

本机调试密码保存在 Git 忽略的 `.local/debug-password.txt` 中。按项目要求，[DebugActivity.kt](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/debug/DebugActivity.kt) 类上方的注释也记录当前调试密码，源码读者可见。常规构建只需[Rust 校验数据](../Client_Android/lib_core/rust/src/debug_password_data.rs)，不会读取密码文件或重新生成密码。如需更换，先在该本机文件写入六位半角数字，保留开头的零，再于仓库根目录运行 [`py -3 -B tools/set_debug_password.py`](../tools/set_debug_password.py)，同步修改或移除旧注释后重新构建 APK。脚本每次生成 16 字节随机盐，更新 600,000 次 PBKDF2-HMAC-SHA256 的派生值。旧安装包仍使用原密码。

调试页沿用 VirtualActivity 和全局 Actionbar。已登录时可临时编辑 IPv4 和端口。点击「测试连接」时，应用按上述规则选择目标地址的 CA，生成临时设备 UUID，建立独立探测连接，不带入原设备标识或登录凭据。「测试连接」不写入配置。「保存」校验地址、端口和 CA 配置，不依赖探测结果。未登录时立即启用保存的地址。已登录时新地址单独保存，原生弹窗提供「稍后」和「退出」。选择「稍后」或关闭弹窗后继续使用原连接，重启仍保持原连接。确认「退出」或以后通过侧栏退出登录时，清除旧会话，再启用新地址。重新保存当前生效的地址可撤销待切换的地址。更换 CA 需退出登录。连点边界可用 `:app:testDebugUnitTest` 运行[本地测试](../Client_Android/app/src/test/java/com/roy/android/ripple/modules/debug/DebugTapCounterTest.kt)。真机验证范围见[交接记录](Handoff.md)。

## 共用资料页

点击侧栏头像查看和编辑本人资料，点击私聊顶部栏头像查看对方资料。两处都把用户 ID 传给 [ProfileActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/profile/ProfileActivity.kt)。页面沿用 VirtualActivity 栈和全局 Actionbar，重建时从 `profile/<用户 ID>` 恢复。

- 侧栏头像进入本人资料使用共享元素动画。移动时隐藏相机按钮，等侧栏完全收起、真实头像恢复后，再以 36 dp 图标中心为轴从 0 缩放到 1，时长 160 ms。按钮仍有 48 dp 点击区域。返回时普通渐隐并水平滑出，侧栏保持关闭。会话列表进入聊天双向均使用普通转场。群消息昵称前的头像与成员资料页双向共享。仅在原消息仍有对应的昵称行、当前绑定和可见区域均有效时才返回原头像。转场使用独立头像视图，保留顶栏群头像。群聊天顶栏与群详情之间仅群头像双向共享。返回时使用离开群详情前记录的头像位置，群已解散或头像不可见时回退为普通转场。
- 在本人或他人资料页点头像可放大。共用 [ChatMediaPreview](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/media/ChatMediaPreview.kt)，从圆形头像展开到完整图片。双指缩放（1–4 倍），拖动查看，单击图片、顶部返回箭头或系统返回键收起。缩略图先参与过渡，按用户和头像文件标识异步读取本机加密原图。头像变更或离开资料页会关闭预览。Ripple Bot 放大应用图标，只有姓名首字的占位图不响应。右下角相机是更换头像的唯一入口。公开用户编号显示为 `@数字`，复制、查找和二维码仍使用原始编号。
- 验收时分别使用照片和默认头像，观察移动途中有无相机图标提前出现。头像移动中、按钮放大中分别快速返回再进入，确认按钮不会消失或停在半大状态。查看对方资料时不显示相机按钮。
- 从私聊进入时，[ProfileTransition](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/ProfileTransition.kt) 以用户 ID 匹配聊天顶部栏和资料页的头像，保留 280 毫秒双向共享元素动画，昵称留在各自界面。资料头像已滚出视口时跳过共享动画。
- 从群成员、联系人及查找结果的头像进入个人资料时，成功完成共享转场的页面才尝试原路返回。返回按用户 ID 在当前可见列表重新定位，绘制前再次检查，避免复用到其他成员。用户退群、群解散、头像移出可见区域或入口已消失时用 220 毫秒普通返回。群聊顶栏到群详情保留共享进入。侧栏是上述规则的例外。
- [AvatarView.origin](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/AvatarView.kt) 按实际挂载、显示状态、用户标识和完整可见范围采样。RecyclerView 复用同尺寸列表项时，子头像已经完整显示，`isLaidOut` 仍可能为假。联系人刷新时复用原行，返回期间只把目标头像设为透明，让快速重入仍能取到起点。
- 回归时用同一页依次点击第三行、第三行、第一行、第二行，每次返回后再点击。检查头像是否从对应位置移动和缩放，返回动画中立即再点一次同一行。长列表另测滚动复用后进入，隐藏目标和群成员消失时应使用普通返回。

- 本人资料页可复制用户 ID。登录后可修改昵称、编辑公开个签、更换或移除头像。个签留空可清除，最多 140 个 Unicode 码点。联系人列表副标题和查找结果展示个签，待处理申请优先显示处理状态。简体中文的空个签显示「这家伙很懒，什么东西都没有留下~」。占位文案只在显示时读取本地化资源，不写进编辑框、加密快照或服务器。昵称去除首尾空白后为 1–32 个 Unicode 码点，拒绝控制字符和双向文本控制符。查看他人资料时没有编辑入口。
- 本人资料的「编辑性别」使用单行自由输入框，提示可见范围和清空方式。原文最多 32 个 Unicode 标量值，拒绝控制符、非法代理项和指定的方向控制符。未修改时不发送该字段，留空提交空字符串，全空格由服务端清空。保持原文提交，服务端校验后去掉首尾空白。空值只在本人资料页显示本地化的「未设置」，查看他人时隐藏整行。新首页快照包含本人和已确认联系人的实际性别值。
- [ProfileSync](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/profile/ProfileSync.kt) 在当前登录期间将一次资料编辑的原始字段、头像副本和操作 ID 保存在内存中。同一服务地址、端口、CA 与同一账号重新认证后可以重试，退出、切换账号或服务时丢弃。进程被回收时未确认的编辑不会自动续发，下次登录先同步当前资料。
- [资料通知](RLServerLayers.md)只携带用户编号与新版本，或提示重新检查可见范围。Android 比对版本，刷新本人、打开的资料、联系人及当前群成员。收到权限变更时先失效其他人的资料、查找结果、成员快照及加密首页摘要，再向服务端重新获取。资料读取或头像下载明确被拒绝时清除相应资料。登录、重连和回到前台也会主动核对，已失效会话的回复不能写回新账号。
- 更换头像可使用相机拍照或从相册选图。相机通过仅限头像缓存目录的 FileProvider 写入临时文件。读取上限为 16 MiB，选图后进入独立的 [AvatarCropActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/profile/AvatarCropActivity.kt)。校正 EXIF 方向，支持拖动、双指缩放、重置和圆形预览。保存时从原始图片选区生成 512 × 512 的 JPEG，移除原始元数据，最大 1 MiB。本人头像在裁剪页提交，收到服务端确认后返回，资料页及侧栏复用同步后的头像。群创建时裁剪结果仅回填表单。移除头像需要再次确认。
- [ProfileSync](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/profile/ProfileSync.kt) 通过已鉴权连接同步资料和可见头像。文件标识未变时复用内存缩略图。更换头像或退出账号后不沿用旧图。登录用户可以读取当前公开头像，头像移除后旧文件不再可通过用户 ID 下载。

## 会话资料入口

聊天页点击顶部栏头像进入详情。私聊按对方 ID 打开 ProfileActivity。群聊通过 [ChatTarget.Group](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatTarget.kt) 传递群 ID、名称及当前账号的 [GroupRepository](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupRepository.kt)，打开 [GroupDetailActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupDetailActivity.kt)。[GroupSync](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupSync.kt) 按登录账号管理群与群内草稿。点击群头像查看群介绍、群号和成员，成员可设置个人免打扰或退出，群主可解散群，退出和解散需弹窗确认。默认建群需要审批。群主可在群详情中处理申请，通过「编辑群资料」修改群名、头像和审批开关。成员列表使用自适应列数的 `GridLayoutManager`，头像下方优先显示本人备注，否则显示昵称，群主使用 MD3 `primary` 和加粗文字。群消息复用私聊的输入栏、表情、选图、录制、播放与失败重试，保留群聊自己的权限和历史分页。群聊按实际可见的消息上报已读，作者查看已读人数。群消息暂不支持单条删除。详见[群聊](Groups.md)。

## 聊天输入与附件

[主页空闲预备](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatViewCache.kt) 在主线程消息队列空闲时逐个创建空白控件，最多准备 1 个输入框、2 个按钮和收发各 6 个消息行。列表滚动时暂停，主页停止时移除调度。未命中时直接创建，不阻塞点击等待缓存，也不读取聊天记录或表情资源。缓存和异步返回的首批消息直接提交列表，布局前确定目标消息及底边偏移。用户开始滚动或离开页面后，之前的异步回调失效。

[ChatComposer](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/composer/ChatComposer.kt) 的输入框初始最小高度 40 dp，随内容增高至 5 行，之后在框内滚动。回车换行，右侧发送按钮提交。Windows 粘贴的 CRLF 在发送前统一为 LF，保留首尾换行和段间空行。单条文本上限为 4096 个 UTF-8 字节，不允许纯空白或其他控制字符。单个附件上限 16 MiB。

[ChatActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatActivity.kt) 使用垂直布局，消息区高度为 0 且权重为 1，输入栏包裹内容。外层聊天页只处理系统栏，输入栏下的占位 View 跟随 IME 动画调整高度。消息区跟着缩短或恢复。消息列表使用 `reverseLayout = true`，保持 `stackFromEnd = false`。列表高度由父布局和输入栏决定，消息行可以变高。聊天列表关闭 `LinearLayoutManager` 的内容自动测量，设置 `setHasFixedSize(true)`，避免系统临时测量整屏内容时提前重新定位。实际高度随键盘变化时仍正常布局。详见[聊天阅读位置](#聊天阅读位置)。

键盘和 [Telegram 离线表情面板](Emoji.md) 共用输入栏下方的一块区域。[ChatKeyboard](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/composer/ChatKeyboard.kt) 从 IME 底部插入量扣除导航栏等系统留白，按屏幕方向、可用宽度和密度把高度保存在应用私有 SharedPreferences。首次使用原有屏幕高度的 36%，限制在 144–320 dp。换面板时保留原有高度，输入法实际高度有变化时用动画过渡。输入框、消息气泡和会话摘要使用 Unicode 文本。首次点击笑脸先展开面板，再异步加载目录和表情资源。首屏表情就绪后按从左到右、从上到下的顺序错开弹出。未打开时不初始化面板。笑脸和键盘通过自绘 Drawable 动画切换，录音与发送图标缩放淡变。语音播放自然结束后恢复播放按钮。

录音和视频共用自定义 [RecordModeDrawable](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/recording/RecordModeDrawable.kt)。内置图标为 24 dp，按钮保留 48 dp 触控区域，按下显示无边框波纹。

- 私聊和群聊点击回形针直接调用系统图片选择器，不申请相册读取权限。系统选择器打开期间保留发起选图的聊天页引用，返回时核对登录状态与当前聊天页，取消时不更改草稿。图片按最长边不超过 2048 像素采样，校正 EXIF 方向，去除原始元数据并编码为 JPEG。透明背景铺白色，动态图仅保留静态画面。预览后点发送，保留原有文字草稿。输入栏的图片点击区域为 48 dp，居中的缩略图为 36 dp，四周留 6 dp 空隙。输入栏和缩略图圆角均为 12 dp。图片不重复显示文字标签。点缩略图可进入全屏预览。
- 发送时 [ChatActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatActivity.kt) 按客户端消息标识跟踪待发项。确认后同一文本沿用原控件，继续保持列表底部，避免迟到回执或历史刷新把旧位置写进阅读记录。[ChatViewport](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/message/ChatViewport.kt) 在列表差异应用后提供目标行及其偏移，布局时直接定位。从历史位置发送时跳过跨屏移动，已在底部时保留新消息入场。拖动、滚轮、加载更早消息、退出或发送失败会结束跟随。
- 输入为空时轻点右侧按钮切换语音和视频，按住开始录制。语音需要麦克风权限，视频还需要相机权限。首次授权后要重新按住。录制不足半秒会丢弃。在线时松手即发送，离线时保留待确认的附件。
- [录制手势](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/recording/HoldToRecord.kt) 支持左滑取消、上滑锁定。锁定后松手继续录制，可直接发送、取消或点停止后预览。返回、窗口失焦或离开页面均取消正在进行的录制。计时从录制就绪开始。
- 列表里的语音气泡使用上下 2 dp 内边距和 48 dp 触控区，仅展示向上取整的录音时长秒数，不显示文件大小。[语音图标](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/media/VoicePlaybackDrawable.kt) 在播放和停止之间以 180° 旋转同步变形。播放时将波形原位换成可拖动的进度条，显示已播放秒数。两者共用 48 dp 触控区，时间标签尺寸固定，避免输入法打开时播放引起列表跳动和顶栏阴影变化。按住暂停并预览时间，松开后从目标位置继续播放。播完、停止、切换消息、失去音频焦点或列表项被回收时收起进度条。录音草稿继续使用输入区原来的预览控件。
- 语音使用单声道 AAC，封装为 M4A，最长 5 分钟。[视频](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/recording/RoundVideoRecorder.kt) 使用 CameraX，最长 60 秒，优先前置镜头，按硬件能力提供切换镜头和补光。录制取景框保留圆形，明确提示发出的 MP4 会包含圆外画面。录制后的封面和播放画面按原始宽高比显示为矩形。已有的正方形视频保持其实际比例。
- 聊天中的图片和视频由 [ChatMediaPreview](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/media/ChatMediaPreview.kt) 从缩略图展开，过渡时长 280 毫秒。预览覆盖整个窗口并隐藏顶栏与状态栏，保留系统导航。图片可双指放大至 4 倍及拖动，轻点或系统返回收起。预览期间暂停可见已读判定和新消息自动跟随。
- 视频首帧就绪后接替封面。点画面切换控件，中心图标在播放三角和暂停双竖线之间变形，底部可拖动定位。播放时静置 3 秒隐藏控件。暂停后拖动保持暂停，播放结束可重播，点画面不会退出。通过系统返回手势或返回键关闭。
- 上传完成后，预览依照当前会话内的发送者、客户端 UUID 和媒体类型跟随服务端确认的消息，不打断播放。关闭时按最新消息 ID 重新查找气泡，目标仍可见时收回原处。消息被删除、页面退出或返回目标已离屏时直接清理预览。退出时恢复顶栏和系统栏，释放播放器与音频焦点。

[ChatPresenter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatPresenter.kt) 在同一条已鉴权的 TLS 连接上串行处理收发、回执、删除、资料和下载。历史只存附件引用。列表可见时下载图片和视频并提取缩略图，语音在可见区域停留 220 ms 后允许低优先级预取，预取上限 2 MiB。点播时先读本地，未命中可复用当前下载。发送和交互请求优先于尚未发起的预取。同一 RPC 连接上已经开始的传输不会被强行中断。真人私聊使用持久发件箱。上传完成前的媒体和未提交的已读、删除操作仍可能随进程结束而丢失。已由服务端提交的记录可通过同步恢复。上传和下载见 [原生传输](../Client_Android/lib_core/README.md) 和 [服务端说明](../Server/README.md)。

### 草稿与待发消息

[ChatDrafts](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/storage/ChatDrafts.kt) 按私聊正 ID、群聊负 ID 区分会话。两类会话均保存文字、Unicode 表情和一份准备完成的图片、语音或视频。仅文字跨设备同步。输入栏返回、切换会话、清除缓存均保留草稿。点 × 只移除附件，清空文字只移除文字。正在录制的内容仍按录制手势的取消规则处理。选图在后台完成处理时，结果只写回原会话。

[DraftStore](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/storage/DraftStore.kt) 使用应用私有的 `drafts.sqlite`，由客户端 SQLite 封装串行读写。Android Keystore 保护会话凭据，草稿使用当次登录的历史密钥，通过 AES-GCM 绑定用途、账号、服务器、CA、设备、会话和字段。恢复原会话可继续读取。退出登录时清理本机草稿，重新登录不复用旧密钥。文字在停输约 1.1 秒、离开聊天、发送或清空时按账号同步，未发送附件留在本机。草稿不纳入缓存清理和附件容量淘汰。见[同步时机与冲突处理](Dialogs.md#文字草稿的保存时机)。首页仅加载文字与附件类型并以强调色显示。私聊图片摘要和图片草稿使用 Material 相册图标，列表不下载原图。服务端当前用画框表情表示图片摘要，同一表情单独作为整条私聊文本发送时，首页也可能将其显示为图片图标，聊天正文不变。

点发送后，提交内容从输入栏转入 [Outbox](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/message/Outbox.kt)。本地气泡先用负 ID，按会话、发送者及 UUID 与历史回显合并，相同文本可独立发送。首页也能显示首条消息尚未提交的会话，本地预览不会用作清除历史的截止 ID。发送中的时钟分针每 2 秒转一圈，时针同期转 30°。服务器受理后时钟旁增加小勾，正式提交后切换为单勾。关闭系统动画时指针静止。

[DeliverySync](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/DeliverySync.kt) 通过 [JNI](../Client_Android/lib_core/rust/src/delivery.rs) 读取真人私聊发件箱。恢复原会话时，从 [Client_Core](../Client_Core/src/delivery.rs) 的持久记录恢复气泡。网络超时不等于失败，继续查询原操作。重试已确认的最终失败时改用新 UUID，不改用户后来输入的草稿。重启后只剩附件描述时，可移除失败项并重新选择附件。

连接先订阅联系人变化，再用 `poll()` 和 `awaitUpdates(timeoutMs)` 按设备事务游标补拉。每次收到撤回，先清除本机消息、附件与首页摘要，再更新活动窗口、其他会话保留的窗口及下载队列。回显确已进入加密历史，或对应删除记录已处理，才核销持久任务。退出登录时，旧任务结束并关闭连接后仅移除该次登录的投递目录。

## 私聊已读、未读和删除

交互参考 [Telegram Android 的 ChatActivity](https://github.com/TelegramMessenger/Telegram-Android/blob/master/TMessagesProj/src/main/java/org/telegram/ui/ChatActivity.java)。时间显示在气泡下方。单条消息显示自己的时间。同一发送者在本地同一天内连续发言，相邻两条间隔不超过 5 分钟时，只显示最后一条的时间。换人、跨日、时间倒退或间隔超过 5 分钟会重新分组。插入、翻页和删除需要刷新相邻项。发出的私聊逐条显示回执，单勾表示消息事务已提交，普通双勾表示服务端已报告送达，强调色双勾表示对方已读。缺少送达回执时可直接从已发送变为已读。会话列表只统计对方发来、仍可见且未读的消息，超过 99 条显示「99+」，无障碍说明提供实际数量。

[VisibleMessages](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/message/VisibleMessages.kt) 仅在私聊处于前台、窗口有焦点、列表静止且没有被预览或录制界面遮挡时检查实际可见的气泡。至少展示气泡和列表两者较小高度的一半，稳定 250 毫秒后再核对。图片和视频需已显示缩略图。切换页面、返回手势、失焦或进入后台时停止判定。滚动经过、预加载以及只看到日期分隔符都不会触发已读。每次只提交实际看到的消息 ID，每批最多 256 条，同步游标不参与未读数计算。

长按消息正文可拖动系统选区手柄，复制选中的文字或全选。选区菜单的「删除消息」针对整条消息，仍需二次确认。长按文字气泡留白可复制原文或删除，长按图片、语音或视频可删除。默认只删除当前账号的服务器副本，其他设备下次同步时移除。本人发送的私聊消息可勾选「同时为对方删除」，默认不勾选。对方自行保存的文件或截图不受影响。

删除成功后按消息身份移除对应行，单条删除走 `BaseListAdapter.removeItem` 和差异更新，保留移除和移动动画。同步清除关联附件与解码预览，更新可见窗口与会话摘要，重新计算未读、时间和日期分隔。删除范围与撤回限制见[消息说明](Message.md)。

## 启动与重新登录

正式账号注册时申请邮箱验证码，注册完成后以邮箱和密码登录。登录页另设[重设密码](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/auth/ResetPasswordActivity.kt)入口。两页共用 [PasswordSetupActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/auth/PasswordSetupActivity.kt) 的交互，验证状态按用途隔离。重设成功返回登录页，只保留邮箱。连接信息和调试入口见[调试入口与会话边界](#调试入口与会话边界)。

登录与注册的邮箱、密码和确认密码使用 [LoginField](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/auth/LoginField.kt) 的 Material 3 描边输入框。表单错误显示在对应字段下方，描边标红并聚焦。密码长度按 Unicode 码点计数。更正后移除错误，保留密码可见性开关。验证码错误由六格描边和下方文字共同提示。

注册使用 [LoginCodeInput](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/auth/LoginCodeInput.kt)。六格按可用宽度居中，预留焦点描边。输入验证码时，[注册页](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/auth/RegisterActivity.kt) 使用宿主已经避开输入法的可见高度，按六格描边的下沿与键盘之间 24 dp 的间距定位。键盘高度变化或从密码框切换焦点时重新计算。可视区域不足以容纳边框和间距时优先保留完整描边。若输入法只报告可见状态、底部占用高度为零，则以系统导航栏上方的可视区域下沿为准。输入或粘贴到六位时收起键盘，提交仍由用户确认。

验证码被拒绝时，六格描边变红并作为整体左右摇动两次，约 420 毫秒内逐渐回到原位。同一错误重复渲染或恢复时不重播，重新输入或离开注册页时停止动画并归位。

旋转时，宿主保留原登录请求和倒计时，另用 [LoginDraft](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/auth/LoginDraft.kt) 暂存密码、确认密码和已输入的数字。仅恢复到同一服务、账号和表单，验证码还要求同一次验证。恢复或丢弃后擦除临时字符数组。注册密码与验证码不进入 Bundle、路由或磁盘，进程被回收后需重填。

登录成功后，[LoginMemory](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/auth/LoginMemory.kt) 保存最近一次成功登录的邮箱。只有勾选「记住密码」时才保存密码。取消勾选即清除已保存密码，邮箱被修改时清空自动填入的密码。邮箱和密码分别经 Android Keystore 密钥与 AES-GCM 加密，绑定账号、设备及服务端点，密码额外绑定邮箱。登录预填独立于静默恢复和草稿，退出后仍按选择回填。

已登录用户再次启动时，根据本机账号标记，直接显示 `DialogListActivity`。不等待网络确认，不先闪现登录页。后台按 [账号协议](../Protocol/ripple/v1/auth.rl) 恢复会话。

[SessionController](../Client_Android/lib_core/src/main/java/com/roy/android/ripple/core/SessionController.java) 的状态机和单元测试位于 [session.rs](../Client_Android/lib_core/rust/src/session.rs)。它独立于网络连接，使用尝试编号忽略迟到的应答。[ChatPresenter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatPresenter.kt) 负责调度恢复、刷新、重试和界面更新。凭据处理见[安全与会话恢复](Security.md)。

1. 静默调用 `ResumeSession`。只有服务器明确拒绝当前凭证，才用刷新凭证调用 `RefreshSession`。成功后更新本机加密会话信息并继续同步。
2. 任一步遇到网络断开、超时、TLS 握手失败或服务器暂时不可用时，保留主界面和加密缓存，按退避策略重试。不得绕过 TLS 校验。
3. 只有刷新重试后服务器仍明确给出不可恢复的凭证拒绝，或用户确认退出登录（`Logout`），才返回登录页。侧栏「退出登录」使用 Material 3 确认框，取消、按返回键或点按框外均保留会话，确认后无需等网络恢复。主页按返回键离开应用不触发退出登录。

## 界面与交互约定

- VirtualActivity 和列表适配器只在构造函数接收页面身份、来源与运行必需的依赖。可选事件声明为默认 `null` 的 `var on…`，在挂载页面或绑定列表前通过 `apply` 按需配置，在事件发生时调用。缺少处理器时不消费对应长按，不提供无效的操作。恢复页面栈时也要重新绑定事件。
- 首页在 `LauncherActivity.bindActivities()` 中选择根页，交给 `ActivityLayout.bind()` 入栈。`ProfileActivity` 的 `ProfileOrigin` 从侧栏、联系人、私聊和群详情四种入口中显式选择，恢复时根据上一页还原。选择附件和录制授权由输入区通过宿主的 `MediaPicker` 调用。

采用标准 Material Design 3（Views）、MVP、纯 Kotlin 布局和 [Reader](https://github.com/iqosjay/Reader) 的 VirtualActivity 机制。这是本工程对全局 Android MVVM 和 DataBinding 规则的特例。`app` 定义泛型 `BaseActivity<P>`，其中 `P` 为 Presenter，最终继承 `VirtualActivity`。`VirtualActivity`、`BaseActivity<P>`、`BaseSettingsActivity<P>` 的构造函数均无参数。具体 Activity 实现 `route`、`presenter` 和 `titleRes` 抽象属性，基类在挂载时读取这些属性。所有原生列表均使用 [RecyclerListView](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/RecyclerListView.kt)，适配器独立成文件。

列表参考 [Reader](https://github.com/iqosjay/Reader/tree/0bd63052d9a71c695546ddfce57eac286648c827/lib_common/src/main/java/com/roy/android/reader/common/widgets) 的做法，挂载时观察适配器，切换适配器或脱离窗口时解除旧观察。空列表使用 [EmptyView](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/EmptyView.kt) 显示图标、说明和可选提示。占位图不占用列表位置，也不参与已读统计。无会话、搜索无结果、联系人为空和私聊暂无消息各有对应的插图或图标。键盘弹出时优先保留文本。连接中和表情分类条等非内容区域按需关闭占位。

### 主题、顶栏与模态侧栏

[设计原则与验收清单](Design.md)适用于所有 Android 界面。主页可用宽度从 840 dp 起并排列出会话及聊天详情，从 1200 dp 起再增加导航栏。列表滚到顶栏下方时改变表面色并增加 3 dp 投影。

[应用主题](../Client_Android/app/src/main/res/values/themes.xml) 继承 `Theme.Material3.DayNight.NoActionBar`。新安装默认使用「涟音紫」，明暗跟随系统。以 Logo 的 `#4014B8` 为种子，用 Material Color Utilities 的 Tonal Spot 标准对比度方案生成[日间](../Client_Android/app/src/main/res/values/colors.xml)和[夜间](../Client_Android/app/src/main/res/values-night/colors.xml)资源。主色角色分别为 `#605790`、`#CABEFF`。背景、容器、正文、次要文字、轮廓与错误提示各用对应角色。

[外观页](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/ThemeActivity.kt) 使用静态示例会话预览当前配色、字号和气泡，不读取用户消息。浅色、跟随系统和深色通过单选分段按钮切换，沿用原有横排宽度阈值，分屏或大字号下空间不足时纵向排列。[ModeButtons](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/ModeButtons.kt) 用 200 ms 在原有 18 dp 勾选和 4 dp 间距内缩放交接，文字同步平移。切换明暗时，揭露前后的分段按钮使用同一组进度。内容最大宽度为 560 dp。侧栏保留日夜快捷切换。

[RipplePalette](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/RipplePalette.kt) 提供五套固定的明暗色彩方案，种子为涟音紫 `#4014B8`、海蓝 `#0061A4`、青绿 `#006B5F`、玫瑰 `#A33964` 和琥珀 `#8B5000`。旧版主色与强调色编辑器及其路由已移除。支持动态取色的 Android 12 及以上设备可开启「使用壁纸配色」，默认关闭。关闭后恢复上次的固定配色，选择任一固定配色会关闭壁纸取色。配色与明暗模式独立保存。切换后沿用圆形揭露，从触控位置展开，并恢复页面栈和外观页滚动位置。

每次挂载页面栈时创建一个主题上下文和一套共用 [Actionbar](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/Actionbar.kt)。小型顶栏高 64 dp，状态栏另留安全距离。标题用 Title Large，副标题用 Body Medium。导航与操作图标为 24 dp，波纹直径 40 dp，触控区域 48 × 48 dp。状态栏和顶栏共用 3 dp 高度的容器，宽屏双栏也只绘制一次投影。普通状态使用容器色，多选时切换到次要容器色。移除各页的滚动监听，列表下拉和键盘高度变化不会再改变顶栏色阶或阴影。搜索框保留圆形揭露。状态栏图标和导航栏图标分别根据背景明度调整。

[MainDrawer](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/MainDrawer.kt) 的模态侧栏从窗口顶部延伸至底部，覆盖主页顶栏。宽度上限 360 dp，并给另一侧至少留出 64 dp。末端两个圆角半径 16 dp，遮罩不透明度为 32%。侧栏和主内容分别处理状态栏、屏幕缺口与底部安全距离。资料区最小高度 176 dp，菜单项最小高度 56 dp。保留屏幕中间右滑跟手、头像共享元素和返回时保持侧栏关闭的交互。

[MenuDrawable](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/MenuDrawable.kt) 统一绘制三横线、返回箭头和叉号。用返回与关闭两个权重插值三笔的端点、旋转角和中线长度，两个权重都为零时显示菜单。侧栏跟手拖动和页面切换直接传入进度。长按进入选择时从当前形状变为叉号，退出恢复原形。完整过渡 200 ms，中途反向按剩余距离缩短。下拉归档与删除范围见[会话操作](Dialogs.md#android-操作)。

长按会话进入多选时，[顶栏](../Client_Android/app/src/main/java/com/roy/android/ripple/widgets/Actionbar.kt) 按屏幕从左到右展开四个操作图标。常规布局依次是置顶、免打扰、归档、删除，镜像布局仍从屏幕左侧开始。四项在 0、30、60、90 ms 启动，各用 96 ms 放大到 1.2 倍，再用 64 ms 回到原尺寸，共 250 ms。只改变图标绘制，48 dp 点击区始终可用。增减选择不重播，快速退出、切页或暂停时结束动画，系统关闭动画时直接显示终态。表情面板的 [PopMotion](../Client_Android/app/src/main/java/com/roy/android/ripple/utils/PopMotion.kt) 仍使用 10 ms 间隔。[单测](../Client_Android/app/src/test/java/com/roy/android/ripple/widgets/SelectionPopTest.kt) 检查两个布局方向、每个图标的起点与终点和两套间隔。

首页连接中、断线和恢复均只更新 Actionbar 标题。断开时点标题重试，恢复后显示应用名称。顶栏占用高度固定，会话列表不让位。侧栏列表图标取主题强调色并校正对比度，菜单和返回图标沿用顶栏配色。退出登录使用普通列表项样式并保留确认框。

### 首页与功能入口

首页 [FloatingMenu](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/FloatingMenu.kt) 参考 Google Drive 录屏。收起时会话列表末端只显示一个 56 dp 的主按钮，内部加号为 24 dp。手指上滑时主按钮在 160 ms 内缩小淡出，下滑时在 200 ms 内放大淡入。按触摸阈值过滤抖动，反向时从当前进度接续。短列表也能响应手指方向，水平手势、惯性滚动和数据刷新不触发。收起后按钮不拦截触摸，列表底部留白保持不变。展开时表面色遮罩覆盖全窗，按钮由圆角矩形过渡为主色圆形，加号旋转 45 度变成关闭图标。自下而上依次展开「群聊」「联系人」「扫一扫」，图标和文字在胶囊内保持原尺寸，沿末端向内揭露，边缘轻微回弹。

[菜单动效](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/FloatingMenuMotion.kt) 共用一个动画时钟，展开 300 ms，收起 240 ms。点关闭键、点遮罩或按返回键可收起，连点从当前帧反向。菜单显示期间阻止触摸穿透与侧滑打开抽屉，并将键盘及无障碍焦点限制在菜单内。搜索、多选和归档页隐藏整组按钮。宽屏时按钮仍与会话列表对齐，菜单项可在有限高度内滚动。

[通知中心](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/notifications/NotificationCenterActivity.kt)按全部、好友、群聊和安全分类。打开通知或将其标为已查看不会授予历史记录访问权。通过设置中的「设备与安全」或缺少密钥的消息进入[设备管理](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/security/DeviceAuthorizationActivity.kt)。新设备选择授权端，原设备在通知中心打开申请，确认两边安全码完全一致后才允许同步。每次连接循环最多同步一批，保留收发消息和来电处理的机会。没有可解密历史的其他登录设备时，无法恢复。详见[可信设备同步](PrivateChats.md#可信设备同步)。

「联系人」沿用主界面右侧搜索按钮和展开动画。输入对方的公开用户 ID 或完整邮箱地址后，按键盘搜索或回车收起键盘并查询。输入过程中不联网查询。已发送的申请显示等待状态，收到的申请可从侧栏「通知中心 → 好友」处理，尚未添加的用户右侧显示圆形添加按钮。邮箱服务已接入 [FindUser](../Protocol/ripple/v1/user.rl)。

「扫一扫」进入 [ScanActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/scan/ScanActivity.kt)，仅请求相机权限。取景区沿用 MFA 的遮罩、四角、渐变扫描线、提示和手电筒，顶栏可从相册选图识别。[TorchDrawable](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/scan/TorchDrawable.kt) 随 CameraX 上报的实际开关状态移动开关、渐亮灯头并展开光束，全程 220 毫秒，快速切换从当前进度反向。CameraX 将亮度帧交给本机 ZXing Core，退出时释放本页绑定。侧栏头像 → 本人资料 → 我的二维码，或群聊头像 → 群资料 → 右上角二维码，均打开 [QRCodeActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/scan/QRCodeActivity.kt)。个人码打开用户查询，点添加图标才会发送申请。群码预填群号，点加入才会提交，已有成员直接打开群聊。

[RippleCode](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/scan/RippleCode.kt) 接受 `ripple://v1/<服务标识>/<user 或 group>/<正整数 ID>` 和 `ripple://v1/<服务标识>/email/<编码后的邮箱>`。邮箱使用小写、UTF-8 表单百分号编码，解码后重新编码必须完全一致。服务标识取当前生效的 `IP:端口` 的 SHA-256 前 10 字节，按小写十六进制编码。用不同地址访问同一服务也会被区分。个人码参照 MFA，以白色为底，调整主题主色明度以确保对比度至少为 7:1。个人码每次打开默认显示 ID，登录邮箱只从本次鉴权读取，不进入资料和持久路由。仅主动切换到邮箱码后才包含邮箱地址，界面提示扫码者可读。所有码都不含会话凭证或密钥。二维码不授予权限，不触发外部链接，用户查询和入群仍由服务器校验。底部「保存到相册」将二维码等倍放大，保留白色静区并关闭滤波，以 PNG 写入 `Pictures/Ripple`。Android 10 及以上通过 MediaStore 待发布记录写入，失败时清除残留。Android 7–9 仅在保存时申请写入权限。

「群聊」进入 [GroupCreateActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupCreateActivity.kt)，沿用全局 Actionbar，路由为 `dialogs → group/create`。页面包含带相机入口的圆形头像、群名称、多行选填介绍、长度提示及创建按钮。可切换到按号加入，返回时恢复输入。[GroupCreatePresenter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/group/GroupCreatePresenter.kt) 跟随当前账号，保留尚未提交的草稿和待确认操作。选图复用系统文档选择器，后台处理图像，页面停止时取消解码。建群成功后关闭表单并打开目标群。

聊天和群聊页保留自身的连接提示。首页不会在列表上方插入提示行。

侧栏「关于」打开 [AboutActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/AboutActivity.kt)。沿用 Reader 的纵向排版，顶部居中显示 96 dp 启动图标、应用名和实际安装包的 versionName。下方按「开发者」「开源」分组，提供邮件、项目地址和应用内[开源许可](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/LicensesActivity.kt)。关于页使用可滚动的独立布局，保留虚拟页面栈、统一顶栏和返回行为。

点击任一组件后进入 [LicenseDetailActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/LicenseDetailActivity.kt)。[许可清单](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/about/LicenseNotice.kt) 按稳定组件标识关联包含 ZXing 和 Rust 依赖在内的离线许可，标题为许可名，副标题为组件名。正文可滚动、选择、复制。详情只从许可列表恢复，不把保存的路由当成文件路径。邮箱和 GitHub 联系入口沿用原行为。

正文包含工程根目录的 LICENSE、Telegram 表情的 NOTICE 和 LICENSE、Apache 2.0 全文、SQLite 版权声明和 [Rust 依赖许可](../Client_Android/app/src/main/assets/licenses/rust.txt)。升级组件时同步核对[正文资源](../Client_Android/app/src/main/assets/licenses/)。

侧栏与主题页共用 [ThemeReveal](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/ThemeReveal.kt)。进入夜间时深色层从按钮向外铺开，返回白天时收拢到按钮。圆形动画 420 ms，波纹与圆边错开 56 ms。旧画面仅暂存在内存。软件画布不包含硬件阴影，截图时在顶栏下方补绘与 3 dp 高度对应的渐变，保持在侧栏遮罩下。正常显示仍由系统绘制真实投影。[LauncherActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/LauncherActivity.kt) 重置旧转场与顶栏，按原路由在同一窗口重新挂载页面、顶栏和侧栏，恢复侧栏开合与主题列表位置，全程保留聊天连接。动画结束后移除覆盖层。

[DayNightDrawable](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/theme/DayNightDrawable.kt) 沿用 Reader 的 24 dp 绘制路径。月牙、圆面和八道光芒通过同一 `sunFraction` 在 240 ms 内变形。截图不含静态图标，覆盖层和实际按钮各持一个 Drawable，跟随同一动画进度，反向时插值同步反转。明暗外观相同的模式切换只保存偏好。

「+ → 联系人」与侧栏「联系人」使用 [ContactsActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/contacts/ContactsActivity.kt)。从加号进入后，点右上角搜索图标输入对方 ID 或完整邮箱地址。邮箱账号向本服务的其他用户发起申请，对方从侧栏「通知中心 → 好友」批准或拒绝请求。未查看的事件显示数字，查看后仍有待办时保留圆点。点击好友资料页底部「发送消息」进入私聊，可收发文字、载入历史、按可见消息标为已读、删除本账号副本或撤回自己的消息。邮箱私聊提供附件选择、按住录音、切换到视频录制、消息预览和播放控件。下载和发送均绑定最初的好友及会话，切换好友时不带入未发送的附件。私聊资料页的「发消息」返回已有会话，保留当前草稿和滚动位置。本人资料页提供头像编辑入口和可复制的用户 ID。

聊天背景使用 `surfaceContainerLow`。输入栏采用 `surfaceContainerHighest` 和 12 dp 圆角。发送气泡使用 `primaryContainer` 与 `onPrimaryContainer`，接收气泡使用 `surfaceContainerLowest` 与 `onSurface`。气泡圆角半径 16 dp，尾部一角 4 dp。发送侧重试容器允许阴影绘制到边界外，时间按连续消息分组显示在气泡下方。跟随列表底部时，[ChatItemAnimator](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/message/ChatItemAnimator.kt) 把从适配器位置 0 开始的新增消息移到可视区下方，与原有行一起向上移动。首次加载、向前翻页与回执替换不重播入场动画。语音条的波形图标用作媒体类型标识，不代表实际振幅。

下列为完整产品的交互目标。群聊已支持入群审批和逐条已读人数，已读名单仍待实现。

- **主界面**　`DialogListActivity` 仅显示会话列表。点击右上角搜索图标，沿用 Reader 搜索框的揭露动画，按聊天正文检索并跳至消息。加号展开「扫一扫」「联系人」和「群聊」。扫码页参照 [MFA 扫描器](https://github.com/iqosjay/MFA/tree/8e48c547196de81aa92f824a37d73eab41006615/app/src/main/java/com/roy/android/mfa/scanner)，用 CameraX 和 ZXing 识别个人码和群码，沿用涟音的虚拟页面和 Kotlin 布局。
- **侧栏与主题**　全高模态侧栏顶部资料区最小高度 176 dp，显示头像、昵称和 ID，右上角提供日夜切换。底部分组列出应用主题、联系人、系统设置、关于、开源许可。日夜切换与主题设置共用同一揭露效果。关于页面中 [开发者邮箱](mailto:iqosjay@gmail.com) 和 [项目地址](https://github.com/iqosjay/Ripple) 均显示完整地址，点击分别打开邮件应用和浏览器。
- **会话**　通过好友申请后才能私聊或发起一对一音视频通话。`ChatActivity` 的聊天交互参考 Telegram。支持文本、Unicode 表情、图片、语音、文件、系统事件、通话记录和 @ 提及。Android 文本选择位置按 UTF-16 计，发送和显示提及时分别转换为协议的 UTF-8 字节范围和界面的 UTF-16 范围。
- **群聊**　支持直接加入或申请加入、同意或拒绝申请、退出及解散。仅展示本人在群期间的消息，重新加入不补齐离群期间的消息。个人静音不改变未读数。群聊中只有消息作者能查看该条消息的已读人数和名单。

## 后台来电与系统通知

在设置中开启「后台来电与消息通知」并允许系统通知。「忽略后台电池优化」读取系统豁免状态，点按可打开应用信息，返回后自动刷新。开启豁免可能增加耗电，仍由用户在系统中选择。

应用和服务共享当前账号与连接。宿主暂停时挂出常驻通知，恢复交互时先处理点按目标，再收起通知。后台和收起提醒都不会把未读消息改成已读。退出登录时清理服务和提醒。具体设置路径、来电接听、消息提醒和系统限制见[后台接收](Calls.md#android-后台接收)。

## 邮箱登录与缓存

注册挑战绑定账号、设备及服务。更换服务后不复用挑战。新服务的 Android Keystore 别名与旧会话隔离。切换服务器时仅在退出登录后启用待切换的地址。

### 聊天阅读位置

参考 Telegram Android [离开时保存或清除位置](https://github.com/TelegramMessenger/Telegram-Android/blob/4a0740dc2a41e53bbb563eee9dafdcf3999bb8d7/TMessagesProj/src/main/java/org/telegram/ui/ChatActivity.java#L31627-L31701)、[重新打开时读取记录](https://github.com/TelegramMessenger/Telegram-Android/blob/4a0740dc2a41e53bbb563eee9dafdcf3999bb8d7/TMessagesProj/src/main/java/org/telegram/ui/ChatActivity.java#L3078-L3086) 和 [首屏应用偏移](https://github.com/TelegramMessenger/Telegram-Android/blob/4a0740dc2a41e53bbb563eee9dafdcf3999bb8d7/TMessagesProj/src/main/java/org/telegram/ui/ChatActivity.java#L22812-L22819) 的处理。对照 [Telegram 反向布局](https://github.com/TelegramMessenger/Telegram-Android/blob/4a0740dc2a41e53bbb563eee9dafdcf3999bb8d7/TMessagesProj/src/main/java/org/telegram/ui/ChatActivity.java#L6686) 与[回到最新消息](https://github.com/TelegramMessenger/Telegram-Android/blob/4a0740dc2a41e53bbb563eee9dafdcf3999bb8d7/TMessagesProj/src/main/java/org/telegram/ui/ChatActivity.java#L16453-L16461)，涟音让最新消息固定在适配器位置 0，屏幕上仍从上到下按时间阅读。通信与缓存保持时间正序，[ChatMessageAdapter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/message/ChatMessageAdapter.kt) 只在提交列表时反转顺序。

- **跟随最新消息**　[ChatHistory](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/storage/ChatHistory.kt) 没有位置记录时，[ChatActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatActivity.kt) 在列表提交时请求 `scrollToPositionWithOffset(0, 0)`。滚动停稳或离开时，仅当位置 0 的实际底边已对齐列表内底边，且服务端没有后续消息时，才清除书签。末条部分可见时仍保存其偏移。点击回到底部时先清除旧位置，再处理滚动和请求。取消了逐帧检查与绘制前补滚。
- **翻看历史**　用户主动滚动会取消跟随。列表稳定后和离开时，将靠近输入栏的可见消息 ID 与距列表底边的偏移（列表高度减下内边距再减消息行底边）加密写入应用私有 SQLite。重进时键盘默认收起，按消息 ID 恢复相对输入栏的偏移。键盘重新展开后，相同消息与输入栏之间的距离保持不变。消息已删除时找后一条，末尾的本地待发送行不参与查找。阅读位置与已读回执独立，按账号和私聊、群聊分别保存，退出账号时清理。
- **分页**　私聊和群聊先加载本地窗口，再与服务端的授权历史对齐。打开最新页时，若缓存还有后续分页，或首页最新消息 ID 已超过缓存末行，则直接请求最新页。拉取更早的消息时若会话版本已更新，继续刷新当前阅读区间，避免把新消息误标为已同步。返回底部后丢弃仍有后续页的迟到历史响应并重新请求最新页。群聊重进时若缓存只有旧页，补取最新页。已有翻页请求时，显式回到最新消息的请求只排队一次。

旧版的顶部偏移与底部偏移含义不同。新书签使用独立的 `positions.bottom.v2` 加密用途，升级后旧阅读位置不再生效。消息、草稿、附件和登录凭据沿用原有存储。

回归时用超过一屏、行高不同的消息，停在靠近输入栏、只露出一部分的一行。退出重进，在每一帧可见消息中核对消息 ID 与像素偏移。分别验证手动滑到底后重进、回执正在刷新时退出、点击回到底部后在下一帧布局前退出。检查末行的布局底边加列表下内边距是否等于列表高度。让首页先收到更新的会话摘要，再打开聊天，首批可见消息应包含新末行。弹出键盘，确认列表高度已变，再测试发送和确认。最后重新打开数据库，验证历史位置仍能恢复，回到底部后旧位置不会复活。只有历史页时先确认仍能向后翻页。

真机回归还要覆盖末条只露出一部分、加载竖图及图片横跨上下边缘的场景。聊天在临时测量时的上限可能大于实际可视高度。PJX110 上观察到临时高度 2376 px、实际列表高度 1836 px，重排把原本正确的锚点推移 540 px。图片加载和重试提示现在使用图片内部的占位区域，缩略图到达前后不增加行高。比较键盘开关两种状态时，应以输入栏上沿对齐重叠区域，避免将键盘本身造成的高度差计为偏移。

### 消息缓存与搜索

- [MessageStore](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/storage/MessageStore.kt) 与首页和阅读位置共用私有 SQLite。每条消息按会话和服务端消息号定位，正文、附件描述、回执和客户端 UUID 放在加密行内。首次显示读取最新 64 条或指定消息前后的窗口，网络请求独立进行。读取缓存不新增已读回执。
- [HistoryRefresh](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/HistoryRefresh.kt) 在登录或静默恢复后核对各会话的修订号和末条消息。复用前台已取得的最新页，用同一连接在空闲时轮流向前翻页，优先处理用户操作。每页在事务中按授权结果替换覆盖区间并清理失效附件。完成后才写入版本。退出登录或确认鉴权失效时清除此库，草稿另存。
- 首页搜索聊天正文，范围包含可见的归档会话，并排除已隐藏的消息。[HistorySearch](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/main/HistorySearch.kt) 等输入暂停 160 毫秒后查询，每批按时间逆序解密 64 行，不分大小写匹配，每次展示 60 个结果。点击摘要直达原消息。首次同步未完和离线时只能检索本机已缓存的记录，不建立明文全文索引。

### 首页与附件缓存

[首页快照](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/storage/HomeCache.kt) 与阅读位置共用私有 SQLite 文件和数据库线程。读取会话凭据后优先恢复本人资料、正式联系人、私聊和群聊摘要、未读数与头像。本人头像和最近 16 条会话的头像优先解码，其他图片在需要时按头像标识读取。头像以独立加密行保存，标识变化或移除后淘汰旧图。首页等首轮列表同步完成后才判断是否展示空数据提示。缓存不赋予群聊权限，也不推进同步游标。完整历史仍由服务端提供。

[附件缓存](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/storage/AttachmentCache.kt) 以会话键（私聊正数，群聊负数）和消息 ID 定位，先核对当前会话和消息，再校验文件标识、长度和 SHA-256。密文总量默认最多 32 MiB，按最近使用顺序淘汰。主动删除成功时移除对应附件和缩略图，刷新时清理已失效的私聊和群聊缓存。缓存使用独立的 AES-GCM 用途标识，与账号、设备和服务器端点绑定。缓存损坏按未命中处理，退出登录或确定鉴权失效后随阅读位置一起清理。

### 缓存管理

登录后进入「设置 → 缓存管理」。[CacheActivity](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/cache/CacheActivity.kt) 在转场完成后逐项统计语音、图片和头像、视频、文件、消息与会话摘要。汇总、分类数字、内存和分段条共用 [CacheAdapter](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/cache/CacheAdapter.kt) 的 560 ms 动画。新结果从当前显示值继续，不推迟统计。磁盘数字按 SQLite 加密字段的实际长度统计，未计数据库页与索引开销。解码预览的内存另列，消息项统计首页快照与消息表的密文长度。可勾选类别并二次确认清理，取消时不删数据。登录凭据、草稿、阅读位置和服务端记录均保留。

## 消息与本地数据

下列状态是帮助页与后续界面共同遵守的业务定义。服务端同步进度和用户已读状态分开处理。

| 状态 | 展示条件 |
| --- | --- |
| PENDING | 本机已有待发送记录，尚未获得服务器保存确认 |
| SENT | 服务器已持久化该消息，对方可以离线 |
| DELIVERED | 接收方至少一台设备已持久化该消息 |
| READ | 接收者实际看到这一条消息，不能据此把前面的消息全部标记为已读 |
| FAILED | 发送遇到不可自动重试的错误 |

服务器持续保存消息、媒体、文件和回执，离线消息不自动过期。账号可同步有权查看的记录。对于[端到端加密的真人私聊](PrivateChats.md)，服务端保留的密文只有发送时已获分发密钥的会话才能解密。恢复原会话与退出后重新登录的效果不同。删除范围以用户确认的选项为准。历史拉取、事件重放、重新登录和附件下载都要遵守服务端的可见性限制。详见[同步与删除](Synchronization.md)。

`lib_core` 的[通信适配器](../Client_Android/lib_core/rust/src/lib.rs) 在宿主工作线程接收 Java 调用。Android 与 Windows 桌面共用 [Client_Core](../Client_Core/src/) 的鉴权、会话同步、消息、附件及推送处理。Android、CLI 与 Windows 桌面分别使用独立的平台标识。Android 端的 SQLite 封装、Android Keystore 和加密缓存仍由本机管理。

[传输层](../Client_Core/src/transport.rs) 基于 Tokio 的非阻塞 TCP 和 rustls，Android 使用 ring 后端。自研 RPC 直接在 TLS 1.3 上发送 RL，协商 `TLS_AES_256_GCM_SHA384`。四字节大端长度只计算后续正文。服务端可以读取消息，帮助页应明确说明当前未提供端到端加密。好友前台通话的媒体和信令边界见[音视频通话](Calls.md)。

本地使用 SQLite 官方源码，沿用 Reader 的 [Java 数据库接口](https://github.com/iqosjay/Reader/tree/0bd63052d9a71c695546ddfce57eac286648c827/lib_common/src/main/java/com/roy/android/reader/common/sqlite)，由 [Rust JNI](../Client_Android/lib_core/rust/src/jni_sqlite.rs) 调用 SQLite C 接口。连接和语句仅由所属数据库线程操作。适配包名时同步更新 JNI 导出符号与异常类路径。敏感内容用 AES-GCM 加密后再绑定 BLOB，读取时校验并解密。这只保护已加密的字段。不得保留明文备份或把消息原文写入搜索索引、日志和未加密缓存。

## MD3 与 Rust 的验证范围

### 2026-12-27 · 消息历史与媒体

- Release 覆盖安装于 PJX110，原首次安装时间保留。20:48:51 安装的 SHA-256 为 `06b91fb4e70b370f71c14f3793194fe5f4a19e505d381a2101c8ac2c9133c200`，与本地构建一致。宿主启动成功。181 项单测、四种 ABI、Java/Rust 67 项导出、R8 回调、WebRTC 入口、16 KiB 对齐及宿主 JVM 回调检查通过。
- 联系人页实测复用后的头像可见范围为 144 × 144 像素，但 `isLaidOut` 已被清除。修复前按第 3、3、1、2 行顺序打开，只有第一次使用共享转场。修复后在同一页按第 3、3、1、2、1、1 行顺序打开和返回。逐帧记录显示，六次进入均从对应行移至资料头像，六次返回均落在对应行。第二行返回途中点同一行也能重新进入。实机列表只有三行，未覆盖长列表手动滚动。
- 手机独立测试包仅连接一次性账号和隔离数据库。75 条私聊分两页进入 SQLite，切断该包的服务连接并重启后，首页可同时命中群聊及较早的私聊消息，打开时可定位。验证登录记忆开关、退出清理历史并保留草稿、断线恢复后重试下载视频、群成员网格、联系人和群成员头像双向转场、侧栏普通返回，以及资料打开期间解散群后返回及缓存清理。
- 群语音和视频使用合成的静音文件和测试画面，从恢复的草稿经界面发送并在另一账号核对。没有使用真实账号发送、录音或拍摄。扫码灯的硬件开关和单独一位成员退群仍需另测。验证包、临时服务、端口映射和样本已清理。设备上的一次 `screenrecord` 调用未输出文件，最后检查仍有休眠进程，系统拒绝终止，未见活动录屏显示或媒体投影。

2026-12-26 改为 Rust 直接导出 JNI 后，四架构 Release 从 36.00 MiB 降至 19.59 MiB，arm64-v8a 的 `libripple.so` 从 8.09 MiB 降至 3.51 MiB。每个 ABI 的自研库只有 `libripple.so`，依赖自带的 CameraX 库单独保留。131 项 Android 测试通过，Lint 0 错误、48 警告。检查了 58 个 JNI 接口、DEX 和 16 KiB 对齐，并在 API 37 的 16 KiB x86_64 模拟器验证安装和冷启动。此结果对应加入实时通话依赖前的版本。

**2026-12-26 · 语言事件**

- `EventCenter` 为每个事件提供一个具名 `Signal`。每个实例维护自己的订阅者，复用同一套生命周期和广播逻辑。现有语言事件不携带数据，收到通知后从 AppCompat 及当前配置读取实际状态。
- 接口统一为 `subscribe`、`unsubscribe`、`broadcast` 后重新构建 [Ripple.apk](../Builds/Android/Ripple.apk)，SHA-256 为 `8543fec8be6850d6f8f5a462f439f53c196c6e434f8c3df98ca74b4c9d4d5374`。131 项单测通过，含 4 项事件测试。Lint 0 错误、48 个警告，四架构 JNI、R8、16 KiB 对齐核验通过。PJX110 已安装下述改名前的 EventCenter 版，经校验与当时的本地包一致。

- 先将 `193e29a` 中的语言名称版覆盖安装至 PJX110，校验见下。后续本地 `dist/Ripple-20261226-eventcenter-Android-release.apk` 的 SHA-256 为 `39aa737ce6edea194d8a18382f05cc6f2bec9724740d1de33e06e20a7e970420`。四架构、16 KiB 对齐、R8 和每个 ABI 的 58 个 JNI 导出检查通过。单测 131 项通过，含 [EventCenterTest](../Client_Android/app/src/test/java/com/roy/android/ripple/base/EventCenterTest.kt) 的生命周期、派发中增删订阅和线程约束用例。Lint 0 错误、48 个警告。
- API 37 模拟器采用隔离包名的 x86_64 Release，从登录页进入系统设置。改造前从中文改为英文触发 `wm_relaunch_resume_activity`、销毁和创建。改造后通过应用选择五种语言、重复选中、切换跟随系统，以及通过系统更改语言，均未观察到新的宿主销毁、创建或重启事件。验证了同语言下摘要和单选状态、语言页与帮助页打开时系统切换、快速返回、后台恢复和冷启动保持选择。未做耗时基准，未在旧版 Android 或已登录的真机上复测本次语言切换。

**2026-12-26 · 首轮 MD3**

2026-12-26 在 `Client_Android` 配置 `RIPPLE_TEST_SQLITE_LIBRARY` 指向宿主 SQLite JNI 动态库后运行 `.\gradlew.bat :app:assembleRelease :app:testDebugUnitTest :app:lintDebug`。127 项单测全部通过，含 17 项 `ChatHistoryTest`。[RippleThemeTest](../Client_Android/app/src/test/java/com/roy/android/ripple/modules/theme/RippleThemeTest.kt)检查五套明暗配色的角色、正文对比度、壁纸配色互斥。Lint 0 错误、48 个警告。四个 ABI 各验证 58 个 JNI 导出，R8 保留构造器和回调检查、16 KiB 对齐检查均通过。

- 在真机安装后更新语言名并重新打包 [Builds/Android/Ripple.apk](../Builds/Android/Ripple.apk)，SHA-256 为 `b8b46a7630c4500bdd36d2fd8f27d63bc7cea15c4817f2ad5b6364633bae4a1b`。用 `aapt2 dump resources` 核对每个语言名仅有一个原文值，跟随系统保留五套翻译。127 项测试、Lint、R8、JNI 与 16 KiB 对齐重新核验，结果同上。此包随后已通过 `adb install -r` 覆盖安装到 PJX110，设备 APK 与该摘要一致。
- PJX110 已覆盖安装 `dist/Ripple-20261226-md3-Android-release.apk`，设备上 APK 的 SHA-256 为 `4efe77cfa2b6df4c7b6aed00243e6cabf426459e7d31186b98e0bdfffc33800c`，与本机构建一致。未代替用户在真机上操作聊天。
- API 37 模拟器以独立包名、测试 CA、隔离数据库和合成账号运行 x86_64 Release。授权局域网访问后验证登录、全高侧栏、紫色切到青绿、跟随系统切到深色。360 dp 单栏输入草稿后切换至 1024 dp 双栏，再以 1280 dp 和 1.3 倍字体验证导航栏。输入内容与隔离库的草稿逐字节相同，缩回手机宽度和进程重启后仍可见。
- 模拟器检查后还修正了浅色登录 Logo 的前景色、竖排模式按钮间隙及已打开会话的底色。这三处已随最终包编译与安装，未再次逐屏截图。系统壁纸取色、屏幕阅读器和真实触感仍需设备复核。Rust 桥接覆盖 32 种本地标记组合，区分会话布尔值、草稿与隐藏范围。

## 2026-12-26 历史验证（MD2 和旧版 C++ 通信）

以下结果均来自 `dev_m2` 备份前的版本。所列 SHA-256、JNI 数量、性能和设备记录仅对应当时的 APK。

- 20:23 四架构 Release 已通过 `adb install -r` 覆盖安装并启动于 PJX110。手机与 当时的归档 APK 的 SHA-256 均为 `d326aebd6d003b227f962a3c71e16ec34a8d204800df1a12f6c132fb30a3d37f`。Android 宿主测试 125 项全部通过，Debug Lint 0 错误、49 个警告。R8、16 KiB ZIP 对齐、每架构 58 个 JNI 导出、3 个构造器和 7 个回调通过。APK 无相册读取权限。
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
- 仍需验证真实服务下的发送失败及红色按钮重试、锁定录音后预览和发送、视频草稿、相机权限、不同输入法及长列表快速返回。好友通话的权限、测试及限制见[通话说明](Calls.md)。
