# 涟音 Ripple Desktop

Windows 客户端使用 Rust、Win32、Direct2D、DirectWrite 和系统 Rich Edit。程序直接调用 `Client_Core` 的 TLS / Protobuf RPC。桌面设备使用独立的 `WINDOWS_DESKTOP` 登录位置，可以和 Android、CLI 同时在线。

## 本地构建

在仓库根目录使用 MSVC 工具链、Windows SDK、CMake、NASM 和协议编译器。将 `PROTOC` 指向本机的 `protoc.exe` 后运行以下命令。

```powershell
cargo build --release -p ripple-desktop
cargo test -p ripple-desktop
cargo clippy -p ripple-desktop --all-targets --no-deps -- -D warnings
```

启动 `target/release/RippleDesktop.exe`。首次登录使用邮箱和密码。新用户先验证邮箱、设置密码，再自动登录。服务器地址和信任证书固定在应用内。发行版本不读取调试服务器选项。

## 通话与备注

好友私聊页可发起语音或视频通话。首次使用需允许麦克风或摄像头。通话窗口依赖 Microsoft Edge WebView2 Runtime，在独立线程使用系统 Chromium 的 WebRTC 引擎，页面资源随程序编译，信令由 Rust RPC 传输。优先尝试直接连接。若服务端配置 TURN，双方接听后会获取本次通话的短期中继凭据。详见[通话说明](../Docs/Calls.md)。可在好友上下文菜单或聊天详情中设置仅本人可见的备注。清空后恢复昵称。

## 使用

- 左侧依次切换消息、联系人与归档。用搜索框筛选名称、数字 ID 或最近一条消息。点击加号可添加联系人、创建或加入群聊。收到好友申请后，在联系人页接受或拒绝。
- 右键会话或点击聊天右上角的更多按钮，可查看资料、置顶、免打扰、归档或移除。移除仅隐藏本人的列表项并清除草稿。清空双方记录会删除双方在确认边界之前的私聊内容，需要单独确认。
- 在聊天中按 Enter 发送，Shift + Enter 换行。Ctrl + F 聚焦搜索，Ctrl + N 添加联系人，Ctrl + O 选择附件。Esc 返回。可拖动列表右侧边界调整宽度。窄窗口改为单栏。
- 私聊可粘贴剪贴板位图、拖放单个媒体文件或使用附件按钮。支持 JPEG、PNG、WebP、BMP、MP3、M4A、WAV、OGG、Opus、FLAC 和 MP4，原文件上限 16 MiB。发送图片会重新编码为 JPEG。点击气泡或输入框上方的待发送附件直接在涟音中预览。语音消息只标注时长秒数。右键已收发的附件可另存到新文件。
- 图片由 Direct2D 在聊天窗口显示，点击或按 Esc 关闭。音视频由涟音内置播放器打开，使用独立的 WebView2 窗口和本机支持的解码器。支持暂停、拖动进度、调整倍速和音量、静音及重播。方向键可快进或后退 5 秒，Esc 关闭。切换会话、收到来电、注销或关闭主窗口会停止播放。
- 右键消息可复制，私聊支持为自己删除和撤回自己发出的内容。已读只报告前台窗口中可见的消息。群聊使用服务端已有的开放群和文字消息能力，群主可以解散群，成员可以退群。
- 左下角头像进入个人资料，可更新昵称及头像。头像会居中裁成正方形。齿轮打开设置。默认跟随系统明暗，通知隐藏消息内容。默认关窗保留托盘，通过右键托盘图标退出。

## 数据和诊断

- `%LOCALAPPDATA%/Ripple/Desktop` 保存桌面端 SQLite 数据，与 CLI 隔离。数据库按服务器地址和 CA 区分。Windows DPAPI 保护本地密钥。会话、设置、最近历史页、联系人、头像和文字草稿分别使用 AES-256-GCM 加密，记录键作为附加认证数据。密码不会写入数据库。
- 文字草稿经后台线程写入本地，停止输入约 1.1 秒后同步。网络中断保留会话和待同步的文字草稿。收到明确的鉴权拒绝后先使用刷新令牌，刷新也被明确拒绝时才回到登录页。
- 播放器只加载内置文档。应用在内存中识别音视频格式，通过 WebView2 只读共享缓冲区交付媒体，禁止打开外部页面和申请设备权限。预览不写出附件文件。旧版 `Preview` 中的应用临时文件仍会在启动、退出、注销和清理缓存时清除。
- 调试版支持同时设置 `RIPPLE_TEST_PORT`、`RIPPLE_TEST_CA` 和 `RIPPLE_TEST_HOME`。端口只连接本机回环地址，后两项分别指向测试服务器证书和独立测试目录。请使用专用测试账号与临时目录。
- `window.rs` 负责窗口消息和 DPI，`native.rs` 负责输入、文件、剪贴板及托盘，`canvas.rs` 和 `view.rs` 负责绘制，`app.rs` 处理交互与呈现状态，`worker.rs` 独占网络及本地数据，`storage.rs` 和 `media.rs` 分别处理受保护存储及媒体。

## 离屏渲染回归测试

在 Windows 上执行以下命令即可在仓库的 `.local/qa/` 生成 `desktop-*.png`。

```powershell
$env:RIPPLE_RENDER_QA = "1"
cargo test -p ripple-desktop --bin RippleDesktop login_and_conversations
Remove-Item Env:RIPPLE_RENDER_QA
```

测试将实际的 Direct2D 和 DirectWrite 绘制流程输出到内存中的 WIC 位图。测试使用合成数据，覆盖登录、注册、会话列表、私聊及窄窗口，检查 100%、150%、200% 缩放下的控件边界、选中头像与背景的区分、气泡间距和操作区域。测试不读取真实聊天记录，不访问网络或屏幕。原生编辑框仅核对布局，截图中对应区域留空。输入法、托盘、文件选择和真实窗口合成仍需在 Windows 上交互验证。

## 播放器回归测试

预装 WebView2 Runtime 且 PATH 中有支持 AAC、Opus 和 H.264 编码的 ffmpeg 时，运行 `cargo test -p ripple-desktop --bin RippleDesktop embedded_playback -- --ignored --nocapture`。测试以 FFmpeg 合成静音和纯色视频，在独立的隐藏窗口验证播放、暂停、定位、静音、变速、恢复与结束，随后删除测试目录。正常使用桌面端无需安装 ffmpeg。

## 当前边界

桌面端界面当前使用简体中文。群聊尚无附件和服务端逐条已读。附件选择和失败重试队列仅在当前进程保留，其他设备可看到文字草稿。历史分页按需读取。暂不支持任意文件传输、桌面录音、扫码或本地全文搜索。通知使用系统托盘，显示与否受 Windows 通知策略及勿扰模式影响。
