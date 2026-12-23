# 涟音 Android 客户端

最低支持 Android 7.0（API 24）。帮助中心已提供五种语言的资源和 Kotlin 内容模型。尚无可运行的 Android 工程、设置页面或导航宿主。

## 帮助中心接入

入口路径为「主界面侧栏 → 系统设置 → 帮助中心」。[HelpCenter.kt](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/settings/HelpCenter.kt) 只保存资源 ID，不持有 Context 或已翻译的文本。已确认 Android 应用包名为 `com.roy.android.ripple`，创建 app 模块时将 namespace 和 applicationId 均设为此值。

1. 按 Reader 的 [SettingsPresenter](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/app/src/main/java/com/roy/android/reader/modules/settings/SettingsPresenter.kt) 和 [SettingsActivity](https://github.com/iqosjay/Reader/blob/0bd63052d9a71c695546ddfce57eac286648c827/app/src/main/java/com/roy/android/reader/modules/settings/SettingsActivity.kt) 组织设置项。在 `SettingsRowKeys` 新增稳定键 `HELP`，设置页标题采用 `R.string.settings_title`。在设置列表中加入 `Row(SettingsRowKeys.HELP, context.getString(HelpCenter.title), context.getString(HelpCenter.summary))`。
2. 后续在 `perform` 中将 `SettingsRowKeys.HELP` 分派至 `presentActivity(HelpActivity())`。该虚拟页面继承 `BaseActivity<HelpPresenter>`，标题复用 `HelpCenter.title`。返回时保留设置页的滚动位置。上述设置键、Presenter 和页面均为待接入点。
3. `HelpPresenter` 按 `HelpCenter.topics` 顺序输出八组问答。使用独立的 RecyclerView 适配器，每行显示问题与完整答案，分别通过当前页面的 `getString(topic.question)` 和 `getString(topic.answer)` 解析。保留消息状态之间的换行，正文自动换行，不截断，也不要求联网。
4. 系统设置的语言选项依次为跟随系统、英语、简体中文、繁体中文、日语、韩语。按 Reader 的应用语言切换方式更新语言，跟随系统时清除应用覆盖项。切换后重新绑定设置项和已打开的帮助内容。英语使用默认 [strings.xml](../Client_Android/app/src/main/res/values/strings.xml)，其余资源目录为 `values-zh-rCN`、`values-zh-rTW`、`values-ja`、`values-ko`。所有可见文案和无障碍说明均使用字符串资源。

## 启动与重新登录

首次使用且从未登录时进入邮箱验证码登录页。验证成功自动登录，首次验证自动注册。同一账号可同时登录一台 Android 设备和一个 Windows CLI，同平台新登录替换旧会话。

已登录用户再次启动时，从本机加密缓存读取账号，直接显示 `DialogListActivity`。不等待网络确认，不先闪现登录页。后台按 [账号协议](../Protocol/ripple/v1/auth.proto) 恢复会话。

控制器与宿主的职责见 [安全与会话恢复](Security.md)。[C++ 测试入口](../Client_Android/lib_core/src/test/cpp/session_controller_test.cpp) 为 `ripple::test::check_session_controller()`。后续测试目标需要包含 `lib_core/src/main/cpp`，并链接控制器实现。目前仅提供源码。

1. 静默调用 `ResumeSession`。只有服务器明确拒绝当前凭证，才用刷新凭证调用 `RefreshSession`。成功后更新本机加密会话信息并继续同步。
2. 任一步遇到网络断开、超时、TLS 握手失败或服务器暂时不可用（包括 5xx）时，保留主界面和加密缓存，按退避策略重试。不得绕过 TLS 校验。
3. 只有刷新重试后服务器仍明确给出不可恢复的凭证拒绝，或用户主动选择退出登录（`Logout`），才返回登录页。主动退出本机账号时无需等网络恢复。

## 界面与交互约定

采用 Material Design 2、MVP、纯 Kotlin 布局和 [Reader](https://github.com/iqosjay/Reader) 的 VirtualActivity 机制。这是本工程对全局 Android MVVM 和 DataBinding 规则的特例。`app` 定义泛型 `BaseActivity<P>`，其中 `P` 为 Presenter，最终继承 `VirtualActivity`。列表使用 RecyclerView，适配器独立成文件。

- **主界面**　`DialogListActivity` 仅显示会话列表。点击右上角搜索图标，沿用 Reader 搜索框的揭露动画并允许输入。联系人图标的 FAB 按 Reader 的 `FloatingMenu` 向上展开「扫一扫」「手动添加」。扫码页参照 [MFA 扫描器](https://github.com/iqosjay/MFA/tree/8e48c547196de81aa92f824a37d73eab41006615/app/src/main/java/com/roy/android/mfa/scanner)，用 CameraX 和 ZXing 识别联系人二维码，沿用涟音的虚拟页面和 Kotlin 布局。
- **侧栏与主题**　DrawerLayout 顶部高 176dp，显示头像、昵称和 ID，右下角提供日夜切换。底部分组列出应用主题、联系人、系统设置、关于、开源许可。直接复用 Reader 的 [主题页面和揭露动画](https://github.com/iqosjay/Reader/tree/0bd63052d9a71c695546ddfce57eac286648c827/app/src/main/java/com/roy/android/reader/modules/theme)，日夜切换与主题设置共用同一揭露效果。关于页面中 [开发者邮箱](mailto:iqosjay@gmail.com) 和 [项目地址](https://github.com/iqosjay/Ripple) 均显示完整地址，点击分别打开邮件应用和浏览器。
- **会话**　通过好友申请后才能私聊或发起一对一音视频通话。`ChatActivity` 的聊天交互参考 Telegram。支持文本、Unicode 表情、图片、语音、文件、系统事件、通话记录和 @ 提及。Android 文本选择位置按 UTF-16 计，发送和显示提及时分别转换为协议的 UTF-8 字节范围和界面的 UTF-16 范围。
- **群聊**　支持直接加入或申请加入、同意或拒绝申请、退出及解散。仅展示本人在群期间的消息，重新加入不补齐离群期间的消息。个人静音不改变未读数。群聊中只有消息作者能查看该条消息的已读人数和名单。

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
