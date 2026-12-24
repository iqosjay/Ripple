# 安全边界与会话恢复

当前工程提供 [TLS 连接检查和 Android / Windows 双账号演示](Connection.md)、会话控制逻辑和数据库定义。连接检查不使用账号凭证。[独立邮箱入口](Email.md) 已接入腾讯云邮件推送接口，实际投递需要云端验证。可选的 [MySQL 演示](Database.md) 会将聊天和附件写入本机，尚未加密落盘，仅限隔离环境使用合成数据。

只有显式使用 `--demo` 时，服务端才允许 Alice 和 Bob 在本地控制台读取一次性验证码。演示仅供可信测试网络使用，验证码绑定到请求连接。Windows CLI 的登录态随连接结束。Android 演示会话绑定设备，可在同一服务进程中恢复。不要录屏、记录控制台输出或在公网开放演示服务。自动化测试只在显式设置 `RIPPLE_DEMO_ALLOW_PIPE=1` 后支持 Windows 管道读取，使用单独的测试证书目录。APK 的公开签名文件不得用于服务端、CA 或账号认证。

## Android 演示会话

默认演示只在内存保存登录状态，启用 MySQL 和应用密钥后可恢复 Android 会话，访问令牌有效期 15 分钟，刷新令牌有效期 30 天，服务重启会提前失效。刷新时同时轮换两个令牌。上一次刷新响应丢失时，用原刷新令牌与同一操作 ID 重试可取回同一结果，仅保留到下一次轮换、退出、替换或会话失效。演示参数不决定正式账号策略。

Hello 中的 `client_version = "0.1.1"` 仅表示客户端能接收演示推送，不授予消息访问权。服务端在登录、恢复或续期成功后才建立订阅，每次推送前复查当前会话和访问有效期。新登录替换旧会话后，原连接不能继续领取已排队的消息。客户端按连续同步序号补齐遗漏，收到事件不代表已读。

手机端在私有偏好设置中保存公开演示账号编号、公开 CA、地址和设备 UUID。导入证书时只接受单张 CA 的 PEM 文件，应用内保存副本，无需安装到系统。退出登录会清除本机演示账号和会话，保留服务器设置。更换 CA 时，需在未登录状态进入调试页，重新核对指纹并测试连接。已登录时可保存待切换的 IP 和端口。会话凭证与原 IP、端口、设备标识和 CA 绑定。选择「稍后」仍使用原配置，清除旧登录会话后才启用已保存的新地址。登录页和侧栏底部的版本号均需在 1.2 秒内连点 5 次并输入六位固定调试密码。返回键和点击弹窗外均不能取消验证。进入后台会清空输入并中止本次校验。已登录时可以临时编辑 IP 和端口。探测使用当前 CA 与新生成的临时设备 UUID，不发送原设备标识和登录凭据，不更新已保存的连接。Debug 和 Release 均执行该检查。

调试密码仅用于防止误入本机配置页，独立于演示登录验证码。APK 中的原生代码只保存随机盐、迭代次数和派生值。源码中 DebugActivity 类上方的注释公开了调试密码，分发源码时应视为已公开。六位数字的选择范围有限，不能作为服务端鉴权凭据，也不能替代 TLS 身份验证。原生实现使用 [PBKDF2-HMAC-SHA256](https://cheatsheetseries.owasp.org/cheatsheets/Password_Storage_Cheat_Sheet.html#pbkdf2) 派生 32 字节结果，通过 [CRYPTO_memcmp](https://docs.openssl.org/3.0/man3/CRYPTO_memcmp/) 比较固定长度的字节串。更换方式见[调试入口](Android.md#调试入口与会话边界)。

Android Keystore 保护 AES-256-GCM 密钥，令牌与下一次刷新操作 ID 加密后作为一条记录保存，关联数据绑定版本、用途、账号、地址、端口、设备及 CA。Android 使用 SQLite 保存加密消息和同步游标，草稿及媒体原始字节仍在内存。缓存密钥随会话一起由 Keystore 保护，刷新凭证时保留，重新登录时轮换。

系统备份仅允许恢复应用外观，规则见 [Android 备份说明](Android.md#启动语言和备份)。设备 UUID、服务器地址和信任的 CA 属于设备连接状态，不能与加密会话分开迁移到其他手机。

## 登录与免登录

首次使用显示邮箱验证码登录页。服务端在验证成功时原子消费挑战，首次使用的邮箱自动创建账号。验证码短时有效、限制发送频率和失败次数，日志和响应不得泄露验证码。登录成功后加密保存账号、平台、设备标识、会话及凭证。

已登录用户的启动导航由本地账号决定。即使访问令牌过期、设备断网或服务端暂时不可用，也要先显示会话列表和缓存，不能先展示一次登录页。仅当连接已认证后才能允许受保护的远端操作。

| 条件 | 本机界面 | 后台动作 |
| --- | --- | --- |
| 首次使用，尚无账号 | 登录页 | SendEmailCode → Login |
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

[session_controller](../Client_Android/lib_core/src/main/cpp/session/session_controller.h) 由单个会话执行器管理，宿主负责网络、持久化与页面切换。首次未登录使用 kNoAccount，冷启动有账号使用 kSavedAccount。验证码登录成功后以 kAuthenticated 重新创建控制器并直接同步。

1. 使用可信的本地登录标记初始化控制器，在发起网络请求前读取 `current_screen()`。同一账号和服务器的连接回调必须属于当前控制器实例，换号或切服后丢弃旧实例的任务。
2. Hello 成功时调用 `on_transport_ready()`。按照返回的 kResume 或 kRefresh 发送一次 RPC，捕获 `attempt()`。收到对应响应时检查当前账号、连接、尝试号和会话，丢弃旧回调。刷新成功的凭证必须在发布为当前状态前安全写入。
3. 把结果映射为 kAccepted、kCredentialRejected、kTemporaryFailure，调用 `on_reply`。只有明确的最终凭证拒绝映射为 kCredentialRejected。断线调用 `on_transport_lost()`，同一时刻只保留一个重试定时器。续期临时失败后仍重试续期，不重新开始验证码登录。
4. SessionRevoked 只作用于匹配的 session_id，调用 `on_revoked()`。收到 kRetryLater 后按照退避策略重新建立连接或重试。收到 kSynchronize 后开始同步，收到 kClearSession 后删除本机凭证并隔离账号缓存。用户退出调用 `on_logout()`，不要等待服务器响应。
5. Android 和 Windows CLI 各允许一个有效会话。服务端按账号和平台原子替换旧会话，旧凭证不能再换取新凭证。续期的重复请求必须考虑响应丢失，在同一个 operation_id 下安全完成，不能意外踢掉正常设备。

## 连接与本地持久化

- TCP 上使用 TLS 1.3 和 TLS_AES_256_GCM_SHA384，校验证书链、有效期和连接身份。设置页输入 IP 时必须匹配证书中的 IP SAN。局域网联调使用受信任的开发 CA，禁止跳过验证或降级明文。禁止在 TLS 早期数据中发送写操作。
- Android 兼容 API 24，需在原生核心提供 TLS 1.3 实现。使用成熟库，不自行封装 RSA 密钥分发或 CBC 加密流程。不得混用网络密钥与本地存储密钥。
- Android 使用官方 SQLite 源码和 Reader 封装。将敏感字段加密为 BLOB，使用 Android Keystore 保护密钥。AES-256-GCM 同密钥下每次加密使用唯一 nonce，并持久化版本、nonce、密文和认证标签。将账号、记录标识和字段用途绑定到关联数据。验证失败不展示内容。
- 附件、缩略图、草稿、搜索索引、通知预览、缓存及系统备份均要单独控制。不能依靠字段加密隐藏表结构或索引。不同账号与不同服务器的凭证、游标和数据应隔离。Windows CLI 需使用操作系统保护凭证。
- 服务端有能力处理明文。数据库可检索元数据与加密正文的边界见 [Database.md](Database.md)。密钥、证书私钥和令牌不能入库到项目仓库或出现在交接、日志和崩溃报告中。

设计依据包括 [TLS 1.3](https://www.rfc-editor.org/rfc/rfc8446.html)、[服务身份校验](https://www.rfc-editor.org/rfc/rfc9525.html)、[Android TLS 支持范围](https://developer.android.com/reference/javax/net/ssl/SSLSocket)、[Android Keystore](https://developer.android.com/privacy-and-security/keystore) 和 [AES-GCM](https://csrc.nist.gov/pubs/sp/800/38/d/final)。
