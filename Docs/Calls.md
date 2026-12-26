# 一对一语音与视频通话

## 试用

1. 用两个不同的正式账号登录，两人互为已接受的联系人。一个账号可以同时在三端登录，同账号的另一台设备不能充当通话对方。机器人及群聊不提供通话入口。
2. 手机和电脑连接可互通的局域网。Android 保持应用前台，Windows 打开桌面程序。Windows CLI 只处理聊天，不订阅来电。
3. 在 Android 好友聊天顶栏点电话图标，选择语音或视频。桌面好友聊天顶栏可直接选择语音或视频。接听后允许麦克风，视频还需摄像头。桌面通话窗口由系统 WebView2 Runtime 承载。
4. 可静音、挂断。Android 可切换扬声器及前后摄像头，Windows 可开关视频。Android 退到后台会结束通话，旋转屏幕保留会话。尚未接入系统电话框架、后台来电推送或通话记录。

## 连接和隐私

- [协议](../Protocol/ripple/v1/call.proto)沿用 TLS 上的自研 Protobuf RPC。登录后使用 `WatchCalls`（103）登记当前前台连接，关闭订阅或断线就释放。不会把 SDP、ICE 写入消息历史、推送重放或日志。服务端可读取通话信令。
- `StartCall`（100）使用 UUIDv4 和好友 ID。有效联系人两个在线端同时收到邀请。一人同一时间仅占一个通话。服务端振铃 45 秒，忙线和不在线分别返回 `CALL_BUSY` 和 `PEER_OFFLINE`。
- `ChangeCall`（101）带操作 UUID。被叫可以接听或拒绝，主叫可取消。最先成功接听的设备取得通话，其他设备结束响铃，后续信令仅发给通话双方。接通后任一方可挂断。接听后 45 秒没有完成信令建立则释放。
- `SendSignal`（102）按方向各自从 1 开始递增。最多 256 个序号，SDP 最多 64 KiB，候选串最多 4096 字节，MID 最多 256 字节。客户端可缓存提前到达的 ICE，待设置远端描述后按序应用。信令失败后结束本次呼叫，不会在新连接自动开启麦克风。
- 媒体由 WebRTC 直接传输，只使用本机 ICE 候选。建立连接时对方可能获知本机网络地址。没有公网 STUN、TURN 或服务器媒体转发。访客 Wi-Fi、客户端隔离、系统防火墙、mDNS 解析受限和跨 NAT 都可能导致失败。请勿向公网开放额外的信令端口。

## 实现和复验

- [Android](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/call/)使用 [WebRTC Android 预编译包](https://github.com/webrtc-sdk/android)，自研 JNI 仍然仅有 `libripple.so`。第三方 WebRTC 及 CameraX 的库由其依赖提供。
- [Windows](../Client_Windows/src/calls_media.rs)在独立 STA 线程中运行 WebView2。`https://call.ripple.invalid/session` 仅是内存文档的安全来源标识，由应用拦截并从 EXE 提供内容。没有本地 HTTP 服务器或外部网页。脚本只交换受限的媒体事件，不接触账号或凭据。主界面继续使用 Win32、Direct2D 和原生输入框。
- 两端共用 [音频电平计算](../Client_Core/src/audio.rs)，使用 [FFmpeg libavutil](../Client_Core/third_party/ffmpeg/README.md) 的浮点点积计算本地 PCM 的均方根电平。音视频编解码、回声消除和媒体链路由 WebRTC 负责。不保存录音。
- 服务端及共享核心测试以 `cargo test -p ripple-server -p ripple-client-core` 执行。编译本地测试服务后，`py -3 -B tools/check_calls.py --mysql-bin <MySQL的bin目录>` 用临时库、临时证书和离线邮件桩验证两端呼叫及本人备注隔离。
- `cargo test -p ripple-desktop --bin RippleDesktop media_loopback -- --ignored` 使用虚拟采集源，在实际 WebView2 内对两端接收的音频字节及视频解码帧逐一确认。Android 使用 [隔离验证工具](../Client_Android/tools/webrtc_loopback/) 与合成视频。两套媒体测试和服务端信令测试分开运行，仍需复核真机与电脑互拨、扬声器、相机切换及网络切换。
