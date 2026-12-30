# 一对一语音与视频通话

## 试用

1. 用两个不同的正式账号登录，两人互为已接受的联系人。一个账号可以同时在多个平台登录，同账号的另一台设备不能充当通话对方。机器人及群聊不提供通话入口。
2. Android 打开应用或保持后台接收，Windows 打开桌面程序。可以在同一局域网或手机蜂窝网络与电脑宽带之间测试。跨网接通可能使用直连，强制中继的复验方法见下文。服务端仅允许 Android 和 Windows 桌面订阅来电，两个 CLI 和 Linux 桌面暂不支持通话。
3. 在 Android 好友聊天顶栏点电话图标，选择语音或视频。桌面好友聊天顶栏可直接选择语音或视频。允许麦克风，视频还需摄像头。Android 17 起请允许本地网络访问，拒绝后只能走可达的中继。桌面摄像头不可用时仍可接收画面并进行语音通话。桌面通话窗口由系统 WebView2 Runtime 承载。
4. 可静音、挂断。Android 可切换扬声器及前后摄像头，Windows 可开关视频。Android 已接通的通话退到后台会结束，旋转屏幕保留会话。尚未接入系统电话框架或云推送。

### Android 后台接收

- 登录后默认开启「设置 → 后台来电与消息通知」。Android 13 及以上向用户请求[通知权限](https://developer.android.com/develop/ui/views/notifications/notification-permission)。拒绝权限或关闭后台接收时，前台聊天和应用内来电仍可用。通知栏的常驻连接项也能关闭后台接收。
- **只隐藏常驻通知**　Android 8.0 及以上打开「设置 → 后台连接通知」，在系统中只关闭「后台连接」，保留应用通知总开关、「消息与申请」和「来电」。返回设置后重新读取渠道状态。系统不提供单独的设置页时尝试打开应用通知列表。Android 7 不支持独立通知渠道。用户控制[通知渠道的可见性](https://developer.android.com/develop/ui/views/notifications/channels)，应用仍按[前台服务要求](https://developer.android.com/develop/background-work/services/fgs/launch)提交通知，系统任务管理器仍可能列出运行中的服务。点通知中的「关闭后台接收」则会停止服务。
- [InboxSession](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/notifications/InboxSession.kt) 管理宿主和服务共用的账号与连接。[InboxService](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/notifications/InboxService.kt) 从可见页面以普通服务启动，保持同一份同步记录。宿主暂停时切到 [specialUse 前台服务](https://developer.android.com/develop/background-work/services/fgs/service-types#special-use)，挂出静默的连接通知。常驻状态、消息与申请、来电分别使用独立渠道。后台来电期间使用 [CallStyle](https://developer.android.com/develop/ui/views/notifications/call-style)，来电结束且仍在后台时恢复连接通知。
- 恢复交互时先按点按的通知打开目标，再[撤下前台服务通知](https://developer.android.com/reference/android/app/Service#stopForeground(int))和现有提醒。应用内保留未读数，仍按原来的可见消息规则上报已读。切换前后台不需要重建账号连接。
- 后台收不到提醒时可点「设置 → 忽略后台电池优化」。状态来自 [Android 电池优化豁免名单](https://developer.android.com/reference/android/os/PowerManager#isIgnoringBatteryOptimizations(java.lang.String))，与通知权限分开。入口优先打开本应用信息，设备不支持时尝试系统电池优化列表。ColorOS 16 的 PJX110 可在应用信息中打开「耗电管理」（Battery usage），选「允许后台活动」（Allow background activity）并确认。可能增加耗电。实测「智能模式」可在亮屏时冻结进程并关闭连接，其他厂商的后台策略可能不同。
- 后台语音或视频来电可从通知接听或拒绝。接听先进入应用，按需请求麦克风和摄像头权限。后台只接收信令，不采集音视频。主叫取消、超时、断线、其他端接听和退出登录都会撤下来电提醒。操作只对应本次邀请。
- 新私聊、群消息、好友申请、设备授权请求和入群申请仅在后台通过系统通知提醒，不在系统通知展示聊天正文。点击消息进入对应聊天，点击好友申请进入通知中心。免打扰会抑制提醒，未读数继续统计。首次同步建立基线，重连、头像变化和同一条消息的回执不重复提醒。
- 依赖存活的进程、联网和系统允许的通知渠道。强制停止、系统回收、网络不可用或厂商后台限制期间无法保证实时送达，重新打开后补同步。正式上架需按分发渠道要求申报前台服务用途。

### Android 来电操作

语音和视频来电都从左侧拒绝或右侧接听按钮开始，向上拖动 56 dp，触感提示后松手确认。松手前可以拉回。轻点、距离不足、横向滑出、第二根手指加入或窗口失焦都会取消。辅助功能和键盘可直接激活按钮。通话中的静音、切换扬声器和挂断仍为单击操作。

[来电提醒](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/call/IncomingCallAlert.kt) 由控制器持有，使用系统默认铃声和来电用途的振动，遵从 Android 的音量和打扰策略。后台准备铃声，旋转时保留同一份提醒。接听时先停止提醒再请求权限。拒绝、对方取消、超时、掉线和离开前台统一清理。头像涟漪和两个上滑提示共用窗口内的动画时钟，关闭系统动画时保留静态指引。

### 在手机上复现来电

[独立测试工程](../Client_Android/tools/incoming_call/) 直接编译正式来电源码。自己的测试入口向控制器送入模拟事件，不连接服务器，不读正式账号，不采集声音或画面。只在测试 APK 中使用反射，正式包没有模拟来电入口。测试会按手机当前策略短暂响铃和振动。

在 `Client_Android` 下运行，连接多台设备时给每条 adb 命令加 `-s <设备序列号>`。如未将 platform-tools 加入 PATH，可用本机 Android SDK 下的 adb.exe 完整路径。

```powershell
.\gradlew.bat -p tools/incoming_call assembleDebug
adb install -r -t tools/incoming_call/build/outputs/apk/debug/RippleAlertCheck-debug.apk
adb shell am instrument -w com.roy.android.ripple.alertcheck/.RingCheck
adb shell am instrument -w -e preview video com.roy.android.ripple.alertcheck/.RingCheck
adb uninstall com.roy.android.ripple.alertcheck
```

- 第一次运行自动检查重复事件、重建宿主、拒绝、远端取消和接听请求权限前停止提醒，成功输出 `OK`。预览命令中的 `video` 可改成 `voice`，最长等候 30 秒，可在屏幕上实际拖动。预览结束仅表示流程结束。
- 断点调试可在 `-w` 后加 `-e debug true`，在 Android Studio 的 Run → Attach debugger to Android process 选择 `com.roy.android.ripple.alertcheck`。从 `RingTest.Session.incoming` 进入 `CallController.receive`，再看 `IncomingCallAlert` 和 `CallWindow`。修改源码后重新打包、安装。详细命令见 [Android 测试指南](https://developer.android.com/studio/test/command-line)。

## 连接和隐私

- [协议](../Protocol/ripple/v1/call.rl)沿用 TLS 上的自研 RL RPC。登录后使用 `WatchCalls`登记当前聊天连接，Android 可由后台接收服务继续持有，关闭订阅或断线就释放。不会把 SDP、ICE 写入消息历史、推送重放或日志。服务端可读取通话信令。
- `StartCall`（100）使用 UUIDv4 和好友 ID。有效联系人两个在线端同时收到邀请。一人同一时间仅占一个通话。服务端振铃 45 秒，忙线和不在线分别返回 `CALL_BUSY` 和 `PEER_OFFLINE`。
- `ChangeCall`（101）带操作 UUID。被叫可以接听或拒绝，主叫可取消。最先成功接听的设备取得通话，其他设备结束响铃，后续信令仅发给通话双方。接通后任一方可挂断。接听后 45 秒没有完成信令建立则释放。
- `SendSignal`（102）按方向各自从 1 开始递增。最多 256 个序号，SDP 最多 64 KiB，候选串最多 4096 字节，MID 最多 256 字节。客户端可缓存提前到达的 ICE，待设置远端描述后按序应用。信令失败后结束本次呼叫，不会在新连接自动开启麦克风。
- 媒体由 WebRTC 负责。优先尝试点对点，配置了中继时也允许服务器反射和中继候选。直连时对方可能获知本机网络地址。过期网卡的单个候选被拒绝时继续尝试其他候选。麦克风状态相同则不重复设置，避免把 WebRTC 返回的“未改变”误判为启动失败。
- 当且仅当被叫接听且通话仍然有效时，被叫在 `ChangeCallResponse.ice`、主叫在 `CallEvent.ice` 各收到自己的 `CallIce`。未接听的设备不获得任何配置。客户端按本次通话 ID 取用一次。服务端给两端生成不同的临时用户名，签发的凭据有效 2 小时，超长通话的中继刷新未验证。共享密钥只存在于服务器。双方的媒体流经 TURN 时仍由 WebRTC 保护，中继可见网络地址和流量。

## 通话记录

- 呼叫进入振铃后，双方的私聊历史与会话预览会在通话结束时收到同一条记录。主叫是消息发送者。通话类型区分语音和视频，已接听的通话记录时长，未接听的显示拒绝、取消或未接。未能发起的忙线和离线呼叫不产生记录。
- `started_at` 为开始振铃的 Unix 毫秒时间。服务端用单调时钟从接听计到结束，`duration_ms` 不含振铃，包含接听后的连接建立过程。未接听时该值为零。已接听或主动拒绝的记录在被叫侧标为已读，取消与未接会保留未读提示。
- `MessageBody.call` 是服务端生成的通话元数据，服务端可以看到双方、通话标识、类型、时间、结果和时长。客户端不能用 `SendMessage` 伪造通话记录。通话媒体、SDP、ICE 和中继凭据不进入聊天历史。普通用户私聊内容仍须使用端到端加密。
- `call_id` 同时作为 `client_message_id`。重试终止操作不会重复写入，也不会恢复已删除的消息。显式挂断、拒绝或取消在消息事务提交后返回成功。超时和断线由进程内队列异步写入，数据库暂时不可用时重试，提交后再通知双方。进程意外退出时，尚未提交的自动结束记录可能丢失。

## 部署 TURN

1. 可复用现有公网主机。使用 [Coturn](https://github.com/coturn/coturn/releases/tag/4.19.2) 4.19.2 的 `turnserver`，安装至 `/opt/ripple-turn/turnserver`。云主机采用 IPv4 一对一映射时须保留端口。只使用 UDP 和 TCP 的 TURN 监听，若需要 `turns:` 还须配置域名和对应证书。
2. 在服务端创建仅 root 可读的 `/etc/ripple-turn` 目录，用安全随机源生成 32 字节随机值，以 64 位十六进制文本保存为 `turn.secret`。从 [中继模板](../Server/deploy/turnserver.conf.in) 生成同目录下的 `turn.conf`，替换公网地址、主机网卡地址以及共享密钥。两文件权限设为 0600。模板禁止转发至内网及环回地址，限制每个临时用户名 6 个分配、全机 24 个分配，按实际带宽调整限额。仅允许受信任的服务器进程读取配置。
3. 将 [服务单元](../Server/deploy/ripple-turn.service) 装到 `/etc/systemd/system/`。将 [Ripple 配置模板](../Server/deploy/turn.conf.in) 填入同一个公网地址后装到 `/etc/systemd/system/ripple-email.service.d/95-turn.conf`。执行 `systemctl daemon-reload`，启动 `ripple-turn` 并重启 `ripple-email`。凭据经 systemd 的 `LoadCredential` 注入。若没有中继，移除该附加配置并重启 Ripple，保持两项环境变量同时未设置。
4. 在[腾讯云轻量应用服务器防火墙](https://cloud.tencent.com/document/product/1207/44577)及主机防火墙允许下表中的入站端口。来源按测试范围设置。媒体走中继会消耗云主机流量，放行前检查带宽、流量包和告警。

| 协议 | 端口 | 用途 |
| --- | --- | --- |
| UDP | 3478 | STUN、TURN 监听 |
| TCP | 3478 | UDP 不可用时的 TURN 连接 |
| UDP | 49160–49200 | WebRTC 媒体中继端口范围 |

5. 从外部网络验证 STUN、带认证的 TURN 分配和双向媒体，最后在手机蜂窝网络和另一网络上的桌面端互拨。仅监听成功或能建立 TCP 连接无法证明媒体可达。正式使用仍用 TCP 7444 传输信令，7443 保持关闭。

## 实现和复验

- Android Release 首次接通会加载 WebRTC 的原生库。其 `JNI_OnLoad` 按名称调用 `org.jni_zero.JniZero.init()`，该类在 `org.webrtc` 包之外。[R8 规则](../Client_Android/app/proguard-rules.pro) 只额外保留这个入口，[发布检查](../Client_Android/tools/check_release.py) 对最终 DEX 中的类名、方法名、静态标志和返回类型做检查。升级 WebRTC 时需对混淆后的包做冷启动接听验证。

- [Android](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/call/)使用 [WebRTC Android 预编译包](https://github.com/webrtc-sdk/android)，自研 JNI 仍然仅有 `libripple.so`。第三方 WebRTC 及 CameraX 的库由其依赖提供。
- [Windows](../Client_Windows/src/calls_media.rs)在独立 STA 线程中运行 WebView2。`https://call.ripple.invalid/session` 仅是内存文档的安全来源标识，由应用拦截并从 EXE 提供内容。没有本地 HTTP 服务器或外部网页。脚本只交换受限的媒体事件，不接触账号或凭据。主界面继续使用 Win32、Direct2D 和原生输入框。
- 两端共用 [音频电平计算](../Client_Core/src/audio.rs)，使用 [FFmpeg libavutil](../Client_Core/third_party/ffmpeg/README.md) 的浮点点积计算本地 PCM 的均方根电平。音视频编解码、回声消除和媒体链路由 WebRTC 负责。不保存录音。
- 服务端及共享核心测试以 `cargo test -p ripple-server -p ripple-client-core` 执行。编译本地测试服务后，`py -3 -B tools/check_calls.py --mysql-bin <MySQL的bin目录>` 用临时库、临时证书和离线邮件桩验证两端呼叫、双方历史与预览、挂断重试、取消与拒绝、断线记录、重启恢复、伪造拦截及本人备注隔离。
- `cargo test -p ripple-desktop --bin RippleDesktop media_loopback -- --ignored` 使用虚拟采集源，在实际 WebView2 内对两端接收的音频字节及视频解码帧逐一确认。Android 使用 [隔离验证工具](../Client_Android/tools/webrtc_loopback/) 与合成视频。两套媒体测试和服务端信令测试分开运行。用户已在同一局域网实测跨端语音和视频，也确认手机蜂窝网通话成功。扬声器、相机切换和通话中途切网仍待专项复测。

- `media_loopback` 默认验证直连语音、不可达中继下的直连和视频。临时设置 `RIPPLE_TEST_TURN_URL`、`RIPPLE_TEST_TURN_USERNAME`、`RIPPLE_TEST_TURN_CREDENTIAL` 后会强制仅用中继，并检查双方确实生成中继候选和解码媒体。默认连续执行语音和视频。要隔离复验，可将 `RIPPLE_TEST_TURN_MEDIA` 设为 `voice` 或 `video`，每次调用使用新凭据。仅使用短期测试凭据，勿将凭据写入日志或仓库。
- Android 在 `Client_Android` 下执行 `gradlew.bat -p tools/webrtc_loopback assembleVoice`，在隔离的 x86_64 模拟器上安装测试 APK 并授权麦克风和本地网络。连接虚拟 Wi-Fi 后运行 `adb shell am instrument -w -r com.roy.android.ripple.webrtctest/.VoiceLoopback`。该测试复用实际通话引擎，检查主叫与被叫发送音频及重复静音后的恢复。
