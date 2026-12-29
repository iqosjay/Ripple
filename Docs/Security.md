# 安全边界与会话恢复

当前实现覆盖 [TLS 连接检查](Connection.md)、邮箱注册、密码登录、会话恢复与授权操作。

[独立邮箱服务](Email.md) 已向所有 IPv4 来源开放 TCP 7444，当前运行中，未启用开机自启。所有收件人共用累计 100 次发送尝试的上限。[发送脚本](../Server/mail/send_code.py)在调用腾讯云 SES SDK 发送前将本次尝试计入主机上的 SQLite 数据库。发送失败也占用额度，重启和跨日均不重置。

## 协议与服务器授权

Hello 的能力字段用于协商。读取联系人、聊天、资料与文件必须通过会话认证，并由服务端检查当前权限。

服务端在登录、恢复或续期成功后才建立订阅，每次推送前复查当前会话和访问有效期。新登录替换旧会话后，原连接不能继续领取已排队的消息。查询和推送共用当前副本的可见性检查。上报已读时身份来自已认证的会话，只允许确认本人可见且由对方发出的消息。作者只能查询自己仍可见的消息的已读名单。回执代表接收方客户端上报的状态，不能证明实际阅读者的身份或阅读程度。

默认删除影响本账号的服务器副本及同账号其他设备。只有作者能为双方撤回自己的私聊消息。已登录用户可用 ID 或完整邮箱精确查询公开昵称、个签与当前头像。响应不含对方邮箱，但命中可表明该邮箱已注册，按发起账号限流。个人二维码默认只含 ID，主动选择邮箱码后，扫码者和持有图片的人都能读取邮箱。只有本人能编辑资料，旧头像引用在替换或移除后失效。

## 浏览器会话

[浏览器连接](Connection.md#websocket-握手约定)使用 HTTPS 与同源 WSS。服务端只接受本机代理转发的升级请求，校验路径、`Host`、`Origin` 和 `ripple.rl` 子协议。反向代理应校验上游 TLS 证书并覆盖 `X-Real-IP`。握手通过后仍须使用平台 6 完成 Hello 和会话认证。代理和应用日志均不应记录 RPC 正文。

[本地会话](../Client_Web/public/session.js)将会话凭据和设备私钥加密后，与不可导出的 Web Crypto 密钥一起写入 IndexedDB，记录不含登录密码。相同来源的脚本可以调用该密钥，整个站点的脚本与发布流程都属于信任边界。Web Locks 限制同一浏览器配置下的同源标签页并发刷新。关闭页面仍保留会话，共用设备上使用后应联网退出。

[Web 首版](PrivateChats.md#浏览器会话)支持好友文字端到端加密。群聊和 Bot 消息由服务端读取。浏览器界面仅在页面内存中保留当前聊天记录和输入草稿。清除网站数据会丢失该浏览器的设备私钥，重新用密码登录无法解密此前的好友文字。

## Windows 与 Linux CLI

[正式入口](../launch_client_email.cmd)使用内置地址和公开 CA。设备会话由当前 Windows 用户的 DPAPI 保护，并按服务器和 CA 隔离。附件下载后校验大小和摘要。行命令不应使用不可信输入。

[Linux CLI](../Client_Linux/README.md) 支持无桌面环境。会话文件由 AWS-LC 的 AES-256-GCM 保护，关联数据绑定服务器和 CA，密钥和密文分别放在用户配置目录和状态目录。私有目录与文件仅授予本人权限。能同时读取两处文件的同一用户进程或管理员也能读取会话，备份和分发需排除两者。退出登录会删除当前会话及对应密钥。

## Android 会话

手机私有偏好设置保存账号标记、服务地址、设备 UUID 和手动导入的公开 CA。内置 CA 只匹配正式入口。退出登录清理会话和本地阅读位置，保留服务设置。参见[服务地址与会话边界](Android.md#调试入口与会话边界)。

登录页和侧栏底部的版本号均需在 1.2 秒内连点 5 次并输入六位固定调试密码。「取消」按钮终止本次请求，清除密码输入并丢弃迟到的验证结果。返回键和点击弹窗外均不会关闭密码框。进入后台会清空输入并中止本次校验。已登录时可以临时编辑 IP 和端口。探测使用目标地址对应的 CA 与新生成的临时设备 UUID，不发送原设备标识和登录凭据，不更新已保存的连接。Debug 和 Release 均执行该检查。

调试密码仅用于防止误入本机配置页，独立于邮箱注册验证码。APK 中的原生代码只保存随机盐、迭代次数和派生值。源码中 DebugActivity 类上方的注释公开了调试密码，分发源码时应视为已公开。六位数字的选择范围有限，不能作为服务端鉴权凭据，也不能替代 TLS 身份验证。[Rust 入口](../Client_Android/lib_core/rust/src/debug_password.rs) 检查 6 位 ASCII 数字后调用 `ring::pbkdf2::verify`，使用 [PBKDF2-HMAC-SHA256](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html#pbkdf2)、16 字节盐和 600,000 次迭代核对 32 字节派生值。校验结束后清空原生输入副本。更换方式见[调试入口](Android.md#调试入口与会话边界)。

Android Keystore 保护 AES-256-GCM 密钥，令牌与下一次刷新操作 ID 加密后作为一条记录保存，关联数据绑定版本、用途、账号、地址、端口、设备及 CA。Android 使用 SQLite 保存加密消息、同步游标和待处理删除。离线删除先在本机隐藏，只有服务端确认后才会跨设备生效。草稿、公开资料、头像和聊天媒体原始字节不写入该历史库。缓存密钥随会话一起由 Keystore 保护，刷新凭证时保留，重新登录时轮换。

系统备份仅允许恢复应用外观，规则见 [Android 备份说明](Android.md#启动语言和备份)。设备 UUID、服务器地址和信任的 CA 属于设备连接状态，不能与加密会话分开迁移到其他手机。

## 登录与免登录

邮箱注册成功时在事务内消费挑战并保存 Argon2id 密码校验值。注册与重设密码使用不同用途的验证码。登录独立验证密码，按收件人、来源和全局限流。Windows CLI 的邮箱会话用当前用户的 DPAPI 加密并按服务地址与 CA 隔离，注册回填不保存密码。验证码短时有效、限制发送频率和失败次数，日志和响应不得泄露验证码。登录成功后加密保存账号、平台、设备标识、会话及凭证。

Android 的[登录预填](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/auth/LoginMemory.kt)只在成功登录后保存加密邮箱。勾选「记住密码」的设备还保存一份独立加密的可回填密码，退出后仍可使用。取消勾选即移除密码密文。共用设备请保持关闭。登录预填不会延长会话有效期。

已登录用户的启动导航由本地账号决定。即使访问令牌过期、设备断网或服务端暂时不可用，也要先显示会话列表和缓存，不能先展示一次登录页。仅当连接已认证后才能允许受保护的远端操作。

| 条件 | 本机界面 | 后台动作 |
| --- | --- | --- |
| 首次注册邮箱 | 注册页 → 登录页 | RegistrationCode → Register，回填后等待用户确认 |
| 邮箱账号登录 | 登录页 | PasswordLogin |
| 已登录后重启 | 会话列表 | TLS、Hello、ResumeSession |
| ResumeSession 成功 | 保留会话列表 | 补齐账号增量 |
| 服务端明确拒绝访问凭证，或当前会话被替换 | 保留会话列表 | 用刷新凭证静默 RefreshSession |
| RefreshSession 成功 | 保留会话列表 | 原子保存替换凭证，再开始同步 |
| 第一次或重试期间断网、超时、证书错误、限流或服务故障 | 保留主界面与缓存 | 提示连接状态，按退避重试未完成的阶段 |
| 静默续期也被明确、不可恢复地拒绝 | 返回登录页 | 清除当前会话，关闭连接，停止当前账号的所有重试 |
| Android 用户点击侧栏「退出登录」 | 显示原生确认框 | 取消或关闭弹窗保留会话，普通返回操作不注销 |
| 用户确认退出登录 | 立即返回登录页 | 取消重试，本机立即注销，在线时尽力通知 Logout，不等待网络恢复 |

普通的权限不足、好友验证失败或某个 RPC 返回 NOT_FOUND 不能视为凭证失效。只有当前凭证的 UNAUTHENTICATED、SESSION_REPLACED 等明确鉴权拒绝才能触发上述流程。暂时无法读取安全存储时应显示本地解锁或恢复提示，不能把读取异常当作从未登录。退出登录与删除账号、清空聊天历史是不同操作。

### 控制器接入约定

Android 的 [SessionController](../Client_Android/lib_core/src/main/java/com/roy/android/ripple/core/SessionController.java) 由单个会话执行器管理。[Rust 状态机](../Client_Android/lib_core/rust/src/session.rs) 独立于连接，宿主通过共享核心执行网络请求，负责持久化与页面切换。首次未登录使用 `NO_ACCOUNT`，冷启动有账号使用 `SAVED_ACCOUNT`。密码登录成功后以 `AUTHENTICATED` 重新创建控制器并直接同步。

1. 使用可信的本地登录标记初始化控制器，在发起网络请求前读取 `currentScreen()`。同一账号和服务器的连接回调必须属于当前控制器实例，换号或切服后丢弃旧实例的任务。
2. Hello 成功时调用 `onTransportReady()`。按照返回的 `RESUME` 或 `REFRESH` 发送一次 RPC，捕获 `getAttempt()`。收到对应响应时检查当前账号、连接、尝试号和会话，丢弃旧回调。刷新成功的凭证必须在发布为当前状态前安全写入。
3. 把结果映射为 `ACCEPTED`、`CREDENTIAL_REJECTED`、`TEMPORARY_FAILURE`，调用 `onReply(attempt, result)`。只有明确的最终凭证拒绝映射为 `CREDENTIAL_REJECTED`。断线调用 `onTransportLost()`，同一时刻只保留一个重试定时器。续期临时失败后仍重试续期，不重新要求输入登录凭据。
4. SessionRevoked 只作用于匹配的 session_id，调用 `onRevoked()`。收到 `RETRY_LATER` 后按照退避策略重新建立连接或重试。收到 `SYNCHRONIZE` 后开始同步，收到 `CLEAR_SESSION` 后删除本机凭证并隔离账号缓存。用户退出调用 `onLogout()`，不要等待服务器响应。
5. 六种平台各允许一个有效会话，同一账号[最多占用五个登录名额](Database.md#登录会话)。同平台重新登录会原子替换该平台的旧会话，旧凭证随之失效。新增平台超过上限时，密码校验通过后返回 `permission_denied`（103），保留其他会话。续期重试使用同一个 `operation_id`，确保响应丢失后仍可恢复。

## 连接与本地持久化

- TCP 上使用 TLS 1.3 和 TLS_AES_256_GCM_SHA384，校验证书链、有效期和连接身份。设置页输入 IP 时必须匹配证书中的 IP SAN。局域网联调使用受信任的开发 CA，禁止跳过验证或降级明文。禁止在 TLS 早期数据中发送写操作。
- Android 兼容 API 24，由共享 Rust 核心使用 [rustls](../Protocol/rust/src/tls.rs) 和 ring 实现 TLS 1.3。使用成熟库，不自行封装 RSA 密钥分发或 CBC 加密流程。不得混用网络密钥与本地存储密钥。
- Android 沿用 Reader 的 Java 接口，经 [Rust JNI](../Client_Android/lib_core/rust/src/jni_sqlite.rs) 调用官方 SQLite。将敏感字段加密为 BLOB，使用 Android Keystore 保护密钥。AES-256-GCM 同密钥下每次加密使用唯一 nonce，并持久化版本、nonce、密文和认证标签。将账号、记录标识和字段用途绑定到关联数据。验证失败不展示内容。
- 附件、缩略图、草稿、搜索索引、通知预览、缓存及系统备份均要单独控制。不能依靠字段加密隐藏表结构或索引。不同账号与不同服务器的凭证、游标和数据应隔离。登录凭据仅由各平台的会话存储管理。
- [真人私聊](PrivateChats.md)的文字、附件和本人草稿由终端加密。服务端仍管理公钥目录、账号关系和投递元数据，可读取通话记录、群聊和 Bot 消息。当前没有独立身份核验和消息级前向保密。数据库边界见 [Database.md](Database.md)。密钥、证书私钥和令牌不得出现在仓库、交接、日志和崩溃报告中。

设计依据包括 [TLS 1.3](https://www.rfc-editor.org/rfc/rfc8446.html)、[服务身份校验](https://www.rfc-editor.org/rfc/rfc9525.html)、[Android TLS 支持范围](https://developer.android.com/reference/javax/net/ssl/SSLSocket)、[Android Keystore](https://developer.android.com/privacy-and-security/keystore) 和 [AES-GCM](https://csrc.nist.gov/pubs/sp/800/38/d/final)。
