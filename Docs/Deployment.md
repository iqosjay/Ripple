# 正式服务部署记录

## 2026-12-31 · Layer 1 重新建库与可靠投递

- **数据范围**　只重建当前 Ripple 的 `ripple_layer1`。32 张表按[建库脚本](../Server/migrations/mysql/0001_layer1.sql)和[最小授权](../Server/deploy/mysql_layer1_grants.sql)初始化，旧附件退出服务目录。切换时只保留系统账号，普通账号、消息和待发任务均为 0。未迁移历史或会话，所有用户需要更新后重新注册。独立 SQLite 计数清零并复查，未更改服务商的计费或额度设置。应用侧上限保持 100。原程序、旧库和附件等仅作受限回滚副本保留，备份目录仅 root 可访问。
- **程序**　14:04:14 校验运行中的 Linux x86_64 musl 程序 SHA-256 为 `a002843573880c41c526ecaaad8715021f0244f16f4e29901c06d76ce7830664`，与上传文件一致。实际 MySQL 8.4 的提交刷盘配置为 1。服务启动后复核自动重启次数为 0，队列正常，新旧协议不并行。
- **站点**　14:04:28 在 Roy 空间原子交换 Ripple 子目录。五个 APK、Windows 两个包和 Linux 两个包均在[官网下载页](https://www.stupidxp.icu/ripple/)，[Web 客户端](https://www.stupidxp.icu/ripple/web/)也已切换。其他站点页面未改动。14:09:12 完成公网逐文件回读，下载页、六份 Web 资源和九个下载包均返回 HTTP 200，16 份文件的 SHA-256 与本地一致。
- **验证**　五个原生平台通过 TLS、浏览器通过 WSS 验证新层握手、心跳及未认证读取拒绝。Chrome 在 360、768 和 1440 像素宽度核对页面。Android 构建包含兼容包和四个单 ABI 包，签名、R8、ELF、76 个 JNI 导出、5 个构造方法和 13 个回调均通过检查。未操作手机或发送真实邮件。

| 下载文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Ripple-arm64-v8a.apk` | 22,836,291 | `3fe3521791a81f2bc306127b3d354717399b4858d7e4a5fe61e2c8ffaf04c680` |
| `Ripple-armeabi-v7a.apk` | 16,297,647 | `49be9afb5b6dad0c219b6a129726ded43098f0357c822830586198772150df66` |
| `Ripple-x86.apk` | 23,867,375 | `57d29bb5598344e1eb718012472c3007c28611da75bf102379935fd19daf2371` |
| `Ripple-x86_64.apk` | 27,145,287 | `e4c6efe4a339de431105f20e186bacfdcb7f49c231a169ea014eaf40b13071b2` |
| `Ripple.apk` | 70,842,404 | `0e2a0c084ecac70d5193b7d9b3da512859854159e5071542f8f48d9e40575d83` |
| `Ripple-CLI-Linux-x86_64.tar.gz` | 10,470,919 | `a470b4cc8cec45ef6d7f37ddf2a18efa279d9141c710e61dab0100a20b6f1a71` |
| `Ripple-Desktop-Linux-x86_64.tar.gz` | 4,650,490 | `ce60683a40a39a3c476d285d422a2ec8b48f72db831a3b26713f28f92a5cbd73` |
| `ripple-email.exe` | 9,555,968 | `f6321bbfddc864be524d65b1d6b14fd83e0be718da2d6e4ed24dedfecf88fb9d` |
| `RippleDesktop.zip` | 7,918,236 | `42b4f79b7c37799991140b8bebbb833331a3986f0b9cd2793e802820df4b931d` |

## 2026-12-30 · 通知中心与可信设备同步

- **范围**　北京时间 10:34:02 至 10:34:04 切换服务端，10:34:26 发布[网页版](https://www.stupidxp.icu/ripple/web/)和[九个下载包](https://www.stupidxp.icu/ripple/#downloads)。六个平台可同时登录，每个平台保留一个会话。建议更新所有使用的客户端，旧版的设备列表校验上限可能导致私聊失败。第 2 层新增[设备授权 RPC](Protocol.md#设备授权-rpc)，服务端继续接受第 1 层握手。
- **数据**　已先在隔离 MySQL 8.4 环境用原表结构和服务账号权限演练。在正式库原地增加 `login_ms`、`ripple_history_transfers` 和 `ripple_history_grants`，同步授予所需权限。切换前后账号、会话、私聊消息及副本、群消息条数一致。旧会话没有首次登录时间，以最近一次签发时间（到期时间减 15 分钟）近似显示。回填后已移除临时默认值。新登录写入实际时间，续期保留原时间。见[表结构](../Server/migrations/mysql/0001_layer1.sql)和[授权脚本](../Server/deploy/mysql_layer1_grants.sql)。
- **运维**　保留旧服务程序及会话表结构的受限备份。旧程序插入会话时不写 `login_ms`，如需回退，先恢复该列临时默认值并评估已有六端会话与设备授权的影响。新 Linux 服务程序 SHA-256 为 `95d18606f8969d83d759d43a5c8dbb73897f82f508f184cb59f448a672113997`。
- **线上验证**　五个原生平台标识分别通过 TLS 的第 1、2 层握手、心跳与鉴权检查。Chrome 在四种宽度下检查下载页，验证 WSS 握手、心跳和未登录请求拒绝，跨来源连接返回 403。核对运行中的服务程序、网页六份资源、下载页、九个安装包和站点其他文件。10:39:00 从公网完整下载上述 16 个发布文件并复查两处目录入口，SHA-256 与本机一致。真实账号数据未用于联调，手机未安装测试。
- **使用边界**　新设备先申请，仍可解密原消息的另一台设备须核对安全码并批准。只有仍可见的私聊能同步。没有可用设备时不提供离线恢复。[授权细节](PrivateChats.md#可信设备同步)包含传输范围、时限与终止行为。

| 下载文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Ripple-arm64-v8a.apk` | 22,686,135 | `0d6e28c71ae6cb8c606258f2870c70fa5e62f1ffea8246201e024e2543ada282` |
| `Ripple-armeabi-v7a.apk` | 16,196,643 | `ea895102565a9e597f1f44e399406324a838161d0663cc83e31be50285347f65` |
| `Ripple-x86.apk` | 23,668,067 | `422a3df88860ad27828bc8c068fad1e00108414325511dcb07fd5b791e4d1eff` |
| `Ripple-x86_64.apk` | 26,978,747 | `496591af0610b22affc6919f14c295eed092893821160eb1ffbf4009c3913cc3` |
| `Ripple.apk` | 70,282,648 | `ae9538de102da556b29be785d0c4f37b8bf5acbb28ca8219f34abbcda0b38ca2` |
| `Ripple-CLI-Linux-x86_64.tar.gz` | 8,067,074 | `79ff9536dcc1d69fd74c54cdc4253252329dd013ef7c287d6f2a67a825da0209` |
| `Ripple-Desktop-Linux-x86_64.tar.gz` | 3,472,525 | `775feb0629e648a405a49383d72fa3e8160d022cfbe88fe3ef2e3bd4044b9ead` |
| `ripple-email.exe` | 7,623,680 | `8c52849e716098278bf3a6e65872d5d93e0235a731abb0dfef9f7126de3eee87` |
| `RippleDesktop.zip` | 7,837,906 | `b836e9cd9290e58b7eb437b96ef810f1271a91dac5a85364f59af8cfd323913c` |

## 2026-12-29 · 终端资料、语言与 Android 聊天

- **范围**　20:53:47 更新[官网下载区](https://www.stupidxp.icu/ripple/#downloads)的 Windows、Linux 命令行客户端、五个 Android Release 包和文件大小。两个桌面包、网页版、聊天服务、数据库及协议均未变。Windows 自建服务用的命令行程序另随 Git LFS 更新。
- **Android**　新增关于页布局、帮助中心的密钥说明、按语言显示解密提示和机器人 AI 回复排版。首次真机安装后，会话列表同步触发空指针。修正 JNI 消息构造函数的 R8 保留规则后重新构建全部架构。只发布修复版。arm64-v8a 已覆盖安装，冷启动恢复会话并正常加载列表。发布前逐包检查签名、ABI、R8、72 个 JNI 导出、5 个构造函数和 10 个回调。新增的 JNI 校验会拒绝旧的构造函数保留规则。
- **终端**　F7 在五种语言与跟随系统之间切换。F4 编辑公开资料，使用方向键裁剪头像。Windows 和 Linux 分别通过 39 和 49 项测试，在临时数据库和模拟邮件下通过两端伪终端联调。发布前确认 Linux 压缩包内两份可执行文件及说明与本机一致。
- **分发**　更新前比对原有九个下载和页面摘要。上传至私有临时目录，复核后按文件替换，最后切换页面。核对目标目录的九个下载和页面后，从公网重新下载七个更新包和页面，字节数和 SHA-256 均与本机一致。arm64-v8a 同时与真机安装包一致。未重启聊天服务。

| 下载文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Ripple-arm64-v8a.apk` | 22,537,030 | `c180e2e0d860d6b91693881587cb53133768409a985304a733909e8b79b06585` |
| `Ripple-armeabi-v7a.apk` | 16,080,306 | `30d035199b47c153edd005ea274db809f36c7db2621590aea20e0cf2b8881e7a` |
| `Ripple-x86.apk` | 23,469,810 | `3628db40016e6a1ae15d2b917fcf9ffdb83652a1a4dc799cdcb0ed9c48dad0d7` |
| `Ripple-x86_64.apk` | 26,813,258 | `e1a1293f9acd16f1ecb2accb613ca5c592b88f18518d01f141016d1eee2d7963` |
| `Ripple.apk` | 69,805,863 | `4982ee25f99eaa688b9962382d9327e863b37e9da8f980c788973d7a36053f82` |
| `ripple-email.exe` | 6,785,536 | `16fee3979e7404198475182b3b21a94a172535a816ad9aa3f1eaa9d94319ed56` |
| `Ripple-CLI-Linux-x86_64.tar.gz` | 7,526,354 | `83c8ea55f707e36a718e4ace5dadeb6a6598c4ccb24fd83515f379d7afb1fd84` |

## 2026-12-29 · Windows 与 Linux 双栏终端

- **发布**　18:37:51 在[官网下载区](https://www.stupidxp.icu/ripple/#downloads)原地替换 Windows 邮箱版、Linux CLI 压缩包及两端的大小标注。站点共 25 个文件逐一校验，另七个下载包和网页版未变。无需重启聊天服务、修改数据库或更新协议。
- **验证**　Windows 的 32 项及 Linux 的 42 项 Release 单测通过。使用临时 MySQL、模拟邮箱、Windows ConPTY 和 WSL Linux PTY 验证输入、焦点、切换会话、窄屏与双栏、加密聊天、已读、草稿和附件。Windows Clippy 与格式检查通过。公网完整回读两个发布包与页面，SHA-256 和本机一致。Chrome 在 320 至 1920 像素的 11 档宽度复核布局，九个下载链接和两个 Web 入口均存在。

| 下载文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| `ripple-email.exe` | 6,416,896 | `4d91d60fcea0b57027018b001123ab66e7193e2db0a9db7cc664e13e8b6f85ca` |
| `Ripple-CLI-Linux-x86_64.tar.gz` | 7,109,441 | `afda3693f65a7a3b862f90bdf4e512f14c64c69359e398c341493cea87f32ce1` |

## 2026-12-29 · 网页版与同源 WSS

- **服务与数据**　17:25:45 完成 `ripple-email.service` 切换。Linux x86_64 musl 正式进程 SHA-256 为 `2f9371fab6a58bfd8718f83cda4061411cdd8ee230522e0f609ecf8e27c2a917`。MySQL 同一条 ALTER TABLE 将 `ripple_layer1.ripple_sessions` 的 `ripple_sessions_platform` 约束从 1 至 5 扩至 1 至 6。每账号同时可续期的平台仍为五个。切换前后账号、会话、私聊及群消息数量相同。未修改邮件发送计数和 Bot 配置。保留管理员可读的上版服务程序、站点配置和会话表结构。
- **入口**　17:26:48 在[官网](https://www.stupidxp.icu/ripple/)首屏和下载区添加[打开网页版](https://www.stupidxp.icu/ripple/web/)。Nginx 负责 HTTPS 和 WSS 反代，验证回环 TLS 上游。Rust 在 7444 上同时处理原生协议和来自本机的 WebSocket 升级。启用 [Web 来源](../Server/deploy/ripple-email.service.d/97-web.conf)及 [Nginx 配置](../Server/deploy/ripple-web.conf)。无需 Node.js 常驻进程。
- **本机验证**　两种系统的 Release 服务端与协议测试各 90 项通过，Windows 格式检查和 Clippy 通过。52 组 RL RPC、11 组隔离 MySQL 回归、9 项 Web 单测和 3 组 Chrome 联调通过。覆盖旧会话编辑资料时替换登录、并发争抢最后一个名额、Web 与 CLI 端到端加密文字互通、群聊、模拟 Bot、状态推送、续期、断线恢复和退出。登录页修正 320 像素宽度溢出后已在 280 至 1920 像素的 24 档宽度复测。
- **公网验证**　桌面和移动宽度分别点击两个入口，确认登录页可用。Chrome 验证安全上下文、CSP、WSS 子协议、Layer 2 握手、心跳和未登录拒绝，跨源请求返回 403。五种原生标识分别通过 TLS 1.3 与 Layer 1、2 握手、心跳及未登录拒绝。HTTPS 回读六个 Web 文件与官网两个更新文件，SHA-256 均与本地一致。远端九个下载包及其余站点文件的校验值保持不变。17:27:20 复核服务自动重启次数为零，Nginx、MySQL、TURN 正常，上传暂存已清理。未在正式服登录个人账号、发送邮件或调用模型。

## 2026-12-29 · Layer 2 私聊动态

- **正式服务**　16:50:56 切换 `ripple-email.service`，TCP 7444 不变，进程对应 Linux x86_64 musl 发布文件的 SHA-256 为 `620e82fd7cf56a5f0f2f9399cb308217cddef26a553e3d5048ef878986bb700e`。智谱适配器 SHA-256 为 `7e432266f6e14be6be80253bce575c33202b9986874260f4ab96394851ccdf2b`，用服务账号完成离线配置检查。保留仅管理员可访问的上一版程序和适配器。数据库结构、账号、会话、聊天记录和独立发信计数未调整，切换前后账号、会话和消息数量一致。
- **联调**　[11 组隔离测试](../tools/check_rl.py)通过。真人动态仅发送至有权限的第 2 层连接。模拟模型覆盖思考和停止、重连、限流、超时及上下文。五个平台标识分别通过公网 TLS 1.3、Layer 1 和 2 握手、心跳及未登录拒绝检查。另用新旧 Windows CLI 和发布包中的 Linux CLI 探测正式服务。未登录真实账号、调用正式模型、发送邮件或操作手机。
- **官网**　16:51:09 原地更新 [Roy 空间](https://www.stupidxp.icu/ripple/#downloads)的涟音页面和九个下载包。320 至 1920 px 的 11 档宽度通过布局、链接和大小检查。已从公网 HTTPS 完整回读九个下载包与十份网站文件，共 182,706,760 字节。Linux CLI 并行下载时低速超时，单独重试通过。最终 19 个 HTTP 200 响应的 SHA-256 及字节数均与服务器和本地一致。16:53 复查自动重启次数为零，MySQL、Nginx、TURN 均正常，上传暂存已清理。

| 下载文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Ripple-arm64-v8a.apk` | 22,469,699 | `32ca177826183421539b460f77eb7f65a158ac6cbc1fc56bfe6a45fb44236316` |
| `Ripple-armeabi-v7a.apk` | 16,012,975 | `cb2f3688b65913a88ec66bee0171259cdd46172158ed39c1954eb8cec854d0d3` |
| `Ripple-x86.apk` | 23,418,863 | `2bc0fe0b239239aadefe916989f45e2d01541d61208bd1bf6334349aa284f77c` |
| `Ripple-x86_64.apk` | 26,745,927 | `8fb0fb856318c8bb56293f9055c89cc1af3ee34ae8184e9ff1062cee21baa474` |
| `Ripple.apk` | 69,705,764 | `aa32dee06a4670d310c9f4a0b253bf70ac10e1f04a91d5ee9b010258d1fed57f` |
| `Ripple-CLI-Linux-x86_64.tar.gz` | 7,049,403 | `f011031f1212099c93675a40f6114f3bdf34ef0f2d9c66cdc522a35606b1246a` |
| `Ripple-Desktop-Linux-x86_64.tar.gz` | 3,266,349 | `9600b534e177ebbc18098d74ee6bb957159795ab15bcfb20bbf219c35d0d1b3f` |
| `ripple-email.exe` | 6,347,776 | `4c2cc8fe3d77b8f8cb5619d05d34cecc1e347cdbf5d60c49dc1f490c9b1c27f2` |
| `RippleDesktop.zip` | 7,628,056 | `e59faef4c1b2f29078b43b14bd9f155481ebe11c87a91cb1c642c501ba1e1cc3` |

## 2026-12-29 · Ripple Bot 连续对话上线

- **服务**　16:24:56 切换 `ripple-email.service`，已核对 Linux x86_64 musl 进程 SHA-256 为 `d73c9e04690163f8611c708bdc8833abd9b780fd5d05a43a688db2818f94e6a8`。正式[模型适配器](../Server/bot/zhipu.py)摘要为 `d4282a6a2c56895e74a972bffb17720daf3acf39580599aa2f72e2fcb4d71fca`。通过服务配置指定适配器及私有密钥文件路径，文件由服务账号持有，权限 0600。旧服务程序及适配器保存于仅限管理员访问的回滚目录。
- **存储**　仅增加 `ripple_bot_chats` 和 `ripple_bot_turns` 两张表并授予[脚本](../Server/deploy/mysql_layer1_grants.sql)所需的表级权限，共 28 张表。沿用任务表，切换时账号、登录会话、消息数量均保持不变。未更改发信配置。
- **验证**　使用服务账号和正式解释器通过适配器向智谱提交两条合成消息。首次请求返回 HTTP 429，间隔后重试，首轮和追问分别用时 0.57 秒、0.85 秒，追问正确复述上文。两次成功请求均使用 `glm-4.7-flash`。仅隔离 MySQL 使用模拟模型验证消息入队、确认、撤销和回复写入，正式验证未登录真实账号或读取真实聊天内容。
- **复查**　切换后五种平台标识均通过公网 TLS 1.3、Layer 1 握手、心跳与未登录权限检查。Windows CLI 连接探测通过，自动重启次数为零，上传暂存已清理。未更换官网包或手机应用。

## 2026-12-29 · 五端私聊加密、通话记录与 Linux 桌面

- **服务**　16:01 切换 `ripple-email.service`。运行进程和 Linux x86_64 musl 发布文件的 SHA-256 均为 `966ae002d6f64db34f9e1f1bfe74db368e0f7818dd4c6b388ef4b3492bc78191`。TCP 7444、RL Layer 1 和手动启动策略保持不变，主机重启后使用 `sudo systemctl start ripple-email`。16:06 复查服务运行正常，自动重启次数为零，TURN、MySQL 与 Nginx 均正常。
- **数据**　切换前在仅 root 可访问的备份目录保存并检查旧服务端、业务库与附件快照。保留账号、联系人、资料、头像和 Bot 消息。删除旧会话，移出旧真人私聊及相关事件、授权副本、会话状态和四个媒体对象，不为旧消息补发密钥。更新客户端后需要重新登录。部署前后独立发信计数库摘要一致。
- **单独重置**　16:07 按用户要求，在 SQLite 写事务内将 [SES 本地计数](Email.md#累计发送上限)从 14 清零。提交后另开只读连接核验，完整性检查通过。未更改 100 次限制、腾讯云用量、模板和凭据，未发送邮件或重启进程。
- **存储和权限**　`ripple_layer1` 启用五个平台、会话续期截止时间、设备公钥、附件回收索引和 Bot 作业表，按[授权脚本](../Server/deploy/mysql_layer1_grants.sql)更新权限。切换完成时共 26 张表。已放置可选的 [AI 适配器](../Server/bot/README.md)，未配置外部服务凭据，普通 Bot 回声不受影响。
- **验证**　预检使用回环临时端口，切换后从服务器回环与公网分别按五个平台验证 TLS 1.3、Hello、Ping，以及未登录访问资料、读取和发布设备公钥的拒绝响应。Windows CLI 在公网完成连接探测。收发、设备隔离和通话结果使用本地隔离账号及模拟信令验证，未用真实用户登录、调用外部模型、发邮件或操作手机。
- **官网**　16:03 原地更新 [Roy 空间](https://www.stupidxp.icu/ripple/#downloads)首页、涟音页面与样式，更新八个安装包并新增 Linux GTK 桌面包。网站链接和其他静态文件保持不变。在 320 至 1920 px 的 11 档宽度检查布局和下载信息。九个下载包与十个静态文件共 183,286,659 字节，已核对服务器端文件，并从公网 HTTPS 逐项完整下载。19 个响应均为 200，字节数与 SHA-256 均匹配本机发布清单，上传暂存已清理。

| 下载文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Ripple-arm64-v8a.apk` | 22,452,371 | `ef48d9f38e30300a48cbdc29363d1b8e34f41a91a566c4545b0680f632b10099` |
| `Ripple-armeabi-v7a.apk` | 16,012,031 | `37ac71fbd9fdc48b03bf3524ff6ffcf9e4bc41f40f1e90483fa1878aff0af247` |
| `Ripple-x86.apk` | 23,385,151 | `2bbdd68ff7303551edbd660e9fc120d09e9f147f075773bf3363fb400b5bb27d` |
| `Ripple-x86_64.apk` | 26,712,215 | `5c8448ea8387da89d9b6976cb2b480ea5e77f7020014ff1911afa9e935f6b3a5` |
| `Ripple.apk` | 69,622,900 | `1e2bbe4fa4d6d667302eab53ea305e4c509501b0c082991e50023a714e676e64` |
| `Ripple-CLI-Linux-x86_64.tar.gz` | 7,273,844 | `ea1a7b0c0cdb839f33d69eafdb63196ba4dc071870815c83e0b21c6ca22cba07` |
| `Ripple-Desktop-Linux-x86_64.tar.gz` | 3,359,064 | `43ec230ff08a7a804ece20920816d1cdd7fc59adf96572fdab4ae9f26f627323` |
| `ripple-email.exe` | 6,708,224 | `fc47d5ab0f2ebb8b4a569288f091a87d0fd4bac30accfb241ac5c30e0b53f0d3` |
| `RippleDesktop.zip` | 7,699,025 | `5d41d2086d2b81422e5ff7eb6b8331d2ed0023bbe1eaf543ec4e618f1f039c56` |

## 2026-12-29 · Linux CLI 上线与终端密码反馈

- **服务**　14:43:56 切换 `ripple-email.service`。运行进程与 `/opt/ripple/ripple-server` 的 Linux x86_64 musl 发布程序 SHA-256 均为 `f01f7e6c3a83ec9c96b84e595eae9f52958946617692fbc6b2cdc7a0aba265c6`。继续使用 TCP 7444、Layer 1 和手动启动设置。主机重启后执行 `sudo systemctl start ripple-email`。
- **数据**　MySQL 8.4.11 在同一条 ALTER TABLE 中替换 `ripple_layer1.ripple_sessions` 的 `ripple_sessions_platform` 约束，允许 Android 1、Windows CLI 2、Windows 桌面 3 和 Linux CLI 4。切换前后均为 3 个账号、2 个会话、1 条资料，独立发信计数未变。
- **验证**　本机 Linux musl 通过 93 项测试，两个终端均验证星号反馈、退格和验证码不回显。预检进程曾与正式服务争用附件目录独占锁，随后改为只在回环 17444 验证握手和心跳。切换后在回环与公网分别用四种平台标识验证 TLS 1.3、Layer 1 握手、心跳及拒绝未登录读取。服务重启计数为零。未登录个人账号、发送真实邮件或操作手机。
- **官网**　14:44:27 在 [Roy 空间](https://www.stupidxp.icu/ripple/#downloads)更新下载页及样式，替换 Windows CLI，新增 Linux CLI。保留 Windows 桌面版、五个 Android 包与站点链接。Chrome 在 320、360、390、768、1024、1440、1920 px 七档宽度核对布局、链接及可见与无障碍包体说明。两个终端均已连接正式服并进入登录菜单。
- **复核**　8 个发布包和 10 个静态文件共 176,425,821 字节。服务器文件与公网 HTTPS 回读的 SHA-256 均与本地一致。Windows CLI 下载中断后重试成功，另用 HTTP 范围请求完整回读，拼接结果与本地逐字节一致。上传暂存已清理。

| 本轮下载文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Ripple-CLI-Linux-x86_64.tar.gz` | 6,712,850 | `1ff82c958b445b38a8b63ffae9564bd62d680dee24bd4975abca7204b792199a` |
| `ripple-email.exe` | 5,740,032 | `4a0fc7ccebdbbfeba930065c6d48d47a1adb8b4b321c562757afc88508d485e8` |

### 查看正式服务日志

SSH 登录后，以下命令分别查看服务状态、跟踪最近 100 条及后续日志、查看当天日志。按 Ctrl+C 结束跟踪，服务继续运行。

```sh
sudo systemctl status ripple-email.service --no-pager
sudo journalctl -u ripple-email.service -n 100 -f
sudo journalctl -u ripple-email.service --since today --no-pager
```

## 2026-12-29 · 邮箱重设密码与 Windows 富文本表情

- **服务**　13:57:53 切换 `ripple-email.service`。运行进程与 Linux x86_64 musl 发布程序的 SHA-256 均为 `aa13906ca3aeb0fe2808f3e02190e53cce8adb94cf9ddc99e89e1342b857b2da`。继续使用 TCP 7444、Layer 1 和手动启动设置。主机重启后需执行 `sudo systemctl start ripple-email`。
- **数据与邮件**　确认没有有效验证码后，仅替换 `ripple_layer1.ripple_challenges`，按[授权脚本](../Server/deploy/mysql_layer1_grants.sql)授予运行账号对密码哈希列的更新权限。切换前后账号、会话、资料数量及独立发信计数一致。保留注册模板，在服务器配置中单独设置 `reset_template_id`，新版发信脚本通过离线检查。
- **验证**　Linux musl 测试通过 100 项，Windows MSVC 通过隔离 MySQL 重设联调。五个 Android Release 通过签名、ABI、R8 和 JNI 检查。回环与公网均用三种平台标识验证 TLS 1.3、Layer 1 握手、心跳、未登录读取拒绝及两项重设请求的空参数拒绝。Windows CLI 公网探测通过。未使用个人账号、发送真实邮件或操作手机。
- **官网**　13:58:43 在 [Roy 空间](https://www.stupidxp.icu/ripple/#downloads)原地更新五个 APK、Windows 桌面 ZIP、邮箱 CLI 和下载页。其他静态文件与符号链接不变。Chrome 在 320、360、390、768、1024、1440 px 六档宽度检查布局、链接和包体大小，均通过。
- **复核**　公网 HTTPS 完整下载 7 个发布包和 10 个静态文件，共 170,133,616 字节，大小与 SHA-256 均与本地一致。确认旧验证码全部过期后删除临时表，正式库共 25 张表。上传暂存已清理，临时端口 17444 已关闭。服务重启计数为零，发信计数保持 12/100，TURN 与 Nginx 运行正常。

## 2026-12-29 · 全新 Layer 1 上线

- **服务**　12:20:37 切换 `ripple-email.service`，继续使用 TCP 7444。Linux x86_64 musl 程序 SHA-256 为 `f5b7a35abf36af9f291832b158948c31e7afaa301b4d0bf4688c3ded0e2eb2e4`，与运行进程一致。保留手动启动设置，主机重启后需执行 `sudo systemctl start ripple-email`。临时回环服务已停止，17444 未监听。
- **数据**　专用新库 `ripple_layer1` 使用 [25 张表](../Server/migrations/mysql/0001_layer1.sql)和[逐表授权](../Server/deploy/mysql_layer1_grants.sql)。初始化时仅有系统账号，附件目录为 `/var/lib/ripple/email-media-layer1`。没有迁移用户、会话、聊天或附件。用户须重新注册。12:27:14 删除 `ripple_auth` 和 `ripple_auth_rl`，复核演示库 18 张表、其他库名和独立发信计数未变。未清理旧附件目录、旧备份或其他应用。魔塔、工资服务、Nginx 和 TURN 均在运行。
- **验证**　Windows GNU 与 MSVC 两套发布程序分别完成六组临时 MySQL 8.4.13 联调，使用本地邮件替身。新版 Linux 服务在回环与公网用三种平台标识完成 TLS 1.3 握手、Layer 1 初始化、心跳、未登录读取拒绝，0、2、3 层均拒绝。删库后重复公网检查和 Windows CLI 探测。未使用个人账号或发送真实邮件。
- **官网**　12:21:10 在 [Roy 空间下载区](https://www.stupidxp.icu/ripple/#downloads)原地更新七个包与页面，仅显示选包信息和下载入口。保留站点指向及两个符号链接。默认 DNS 解析超时后，通过公共 DNS 和服务器解析核实地址，指定主机地址并保留域名、HTTPS 证书验证，完整回读 7 个包和 10 个静态文件，169,805,326 字节与本机文件逐一核对大小和 SHA-256。Chrome 在 320、360、390、768、1024、1440 px 六档宽度核对布局、链接和包体大小。上传暂存已删除。

## 2026-12-28 · RL 第 3 层紧凑编码

- **服务**　20:12:47 直接重启 `ripple-email.service`，沿用单实例 TCP 7444。运行进程和磁盘上的 Linux x86_64 musl 二进制 SHA-256 均为 `73b527ceedf00478f289b8c341e6c527d89fbdea3272a871899077431ea4fe63`。保持手动启动，主机重启后执行 `sudo systemctl start ripple-email`。TURN、Nginx、魔塔和工资服务均在运行。
- **数据**　沿用 `ripple_auth_rl` 的 23 张表与原附件目录，未重建表、清除账号或迁移数据。按本次要求未创建备份，之前的备份保持原样。新写入的 RL 构造器可能无法由旧服务读取，故障恢复优先使用支持第 3 层的服务程序，见[存储边界](Database.md)。
- **验证**　切换前在回环端口、切换后在公网 7444 分别检查 Android、CLI、Windows 桌面标识与第 1、2、3 层的九种组合，均通过 TLS 1.3、层号确认、Ping 及未登录资料请求拒绝检查。临时服务已停止，17444 与 7443 未监听。Linux 服务器上另跑 33 项服务端 Release 测试，全部通过。没有代用户登录或发信。
- **设备**　20:13:07 在 PJX110 保留数据覆盖安装 ARM64 Release，回读的 APK 摘要与下表一致。20:13:12 启动桌面 Release 并确认主窗口响应。未验证真实账号之间的消息收发或通话。
- **官网**　20:14:38 在 [Roy 空间下载区](https://www.stupidxp.icu/ripple/#downloads)完成原地更新。先原子替换七个发布包，再替换下载页。保留 `releases/1798426418773324740` 指向和站内两个符号链接。公网 HTTPS 完整回读七个下载文件与十个静态文件，共 169,675,687 字节，大小和 SHA-256 逐一相符。`/ripple` 返回 301 至 `/ripple/`，`/salary/` 返回 200。已清理远端上传及测试暂存文件。

| 下载文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Ripple.apk` | 68,709,260 | `11addf0fc3c168cd91340892b0c729e70a66d739170ce4a13de8d26a7efda3da` |
| `Ripple-arm64-v8a.apk` | 22,226,859 | `5e06a3db8dad27e46e7f000cc3cc65d1c516b900da62d94b64834f77a94c744c` |
| `Ripple-armeabi-v7a.apk` | 15,835,671 | `c6292d6727fd7424d4810896a024ab5dec9b759987928f4adb16abbf94b4d6e6` |
| `Ripple-x86_64.apk` | 26,437,551 | `8d8b33979903005ef8da61d57408457fc1b6e1a086eca0e2f657feaf3634dabb` |
| `Ripple-x86.apk` | 23,061,335 | `1a88c009df4433ab7fdbc0f4ef51cc332ade13e2f905d58ce853f90b1d93579b` |
| `RippleDesktop.zip` | 7,263,024 | `27f804defe423eddcdd51df09d28bc5720103bfb266a12f653e09afa48a972b3` |
| `ripple-email.exe` | 6,081,536 | `68467533c696ae6fc784918ecf050154afd6b15081a0f619246e9686ad32fcbd` |

## 2026-12-28 · Ripple Language 上线

- **服务**　17:50:44 切换 `ripple-email.service`，沿用公网 7444。Linux x86_64 服务端 SHA-256 为 `f64dc9ad92779f32a16ed7c6e6192c7c072245e0ab867f60f5ef5071e54901c3`。运行程序、环境与磁盘文件已核对。7443 和临时回环端口均未监听。保留原手动启动设置，主机重启后执行 `sudo systemctl start ripple-email`。TURN、Nginx 与魔塔服务均在运行。
- **数据**　正式库为 `ripple_auth_rl`，附件位于 `/var/lib/ripple/email-media-rl`。初始化 14 个脚本、23 张表和独立的逐表权限。用户和群自增编号分别从原库下一个可用编号开始。邮件配置及累计发信计数沿用原文件。原程序、配置、MySQL 和附件在 `/var/backups/ripple/pre-rl-20261228-1736/` 留有受限备份，已按文件核对摘要。旧库和旧附件原位隔离，未迁移账号和历史，旧版用户需重新注册。
- **联调**　Linux 61 项测试通过，Windows 发布版通过六组隔离 MySQL 用例。切换前回环预检及切换后公网检查均覆盖 Android、CLI、桌面三种平台标识与 RL 第 1、2 层。TLS 1.3 握手、层协商、Ping 和未登录资料请求拒绝均通过。Windows CLI 发布版另行通过公网探测。本轮验证未申请真实邮件或使用用户账号。
- **发布**　17:50:44 在 Roy 空间 `releases/1798426418773324740` 原地更新[下载区](https://www.stupidxp.icu/ripple/#downloads)。先替换七个下载文件，再替换下载页。未切换站点指针或复制旧站。Chrome 验证 360、768、1440 像素宽度的注册提示、下载链接、包体大小与布局。保留首页、静态资源及符号链接。`/ripple` 返回 301 至 `/ripple/`，`/salary/` 返回 200。
- **手机**　17:52:29 在 PJX110 保留数据覆盖安装 ARM64 Release，设备回读摘要与官网一致。签名、首次安装时间、通知权限及电池豁免未变，未操作登录界面。
- **公网复核**　通过 HTTPS 完整下载七个发布包和十个静态文件，共 169,539,502 字节，逐个核对长度和 SHA-256，与本地全部一致。已清理临时服务与 23 个上传暂存文件，保留受限服务备份。

| 下载文件 | 字节 | SHA-256 |
| --- | ---: | --- |
| `Ripple.apk` | 68,643,724 | `8635aecc18cbbaf66aaa3bb3855faee4c201407a6abd5a1d40ba4ef3fa7d7a60` |
| `Ripple-arm64-v8a.apk` | 22,210,475 | `73d7fd4dec2c95ad8b6b188e1bc966199e134ae0033892ef90816ee0a95711bb` |
| `Ripple-armeabi-v7a.apk` | 15,835,671 | `22f22f52e47503342f51e492d9f088893289eea6185f825cc2400310bab86630` |
| `Ripple-x86_64.apk` | 26,404,783 | `da7bfa235679c7ff1533b077b0251d184e9e1a77692ce25e2415313a68d2d686` |
| `Ripple-x86.apk` | 23,044,951 | `fa747e6205f050409da2e9a6370cb5bb725e6b8af1225fd91164370ea4b84bf4` |
| `RippleDesktop.zip` | 7,258,502 | `b901caa41340d998a1c399394b4f93979d9c5ec85f5446cffd27d965c1a51292` |
| `ripple-email.exe` | 6,081,024 | `46692f277e993fb511b701b01b8990caf50dd2a2082adb3c3565265eb5c5de14` |

## 2026-12-28 · Android 独立架构包和后台连接通知设置

- 15:57:21 在 PJX110 覆盖安装 ARM64 Release，设备回读 SHA-256 与同架构分发包一致。首次安装时间、系统通知权限及电池豁免未变。没有操作系统通知渠道开关。
- 15:58:47 在 `releases/1798426418773324740` 原地发布[下载区](https://www.stupidxp.icu/ripple/#downloads)。保留兼容包原地址，增加四个独立 APK。先安装文件，再更新样式和网页，逐个原子替换。其余 13 个文件和链接保持不变。上传临时目录已清理，未保留本次更新前的站点副本或旧包，未修改 Windows 客户端、Nginx、IM 服务及数据库。
- HTTPS 完整回读七个下载包和十个静态文件，与对应的本地实体逐字节相同。`/ripple` 返回 301 至 `/ripple/`，`/salary/` 返回 200。Chrome 在 320 至 1440 像素间的 17 种宽度检查下载链接、尺寸、点击区域和布局。修正指定设备时的 Debug 构建后复核五个 Release 摘要，均未变化。

| 文件 | 字节数 | SHA-256 |
| --- | ---: | --- |
| `Ripple.apk` | 69,446,564 | `7f86779f0af456f9de8405c2fd02b0da6049860f33dacd3e558ba4846f76a81f` |
| `Ripple-arm64-v8a.apk` | 22,456,259 | `1f1a7f06997b7eb9f2ff66b6b6ef283c3998f2030f28689212139e7c6cb454ac` |
| `Ripple-armeabi-v7a.apk` | 15,966,767 | `239516df2ad74efcc044686f6a6d2a9fb35e6996b7b3e2d936bae3c6939faea7` |
| `Ripple-x86_64.apk` | 26,634,183 | `ab2cb2e53906d00992511e81f6e2e34aa04831db87102d9cb448463c2193c90c` |
| `Ripple-x86.apk` | 23,241,583 | `33adaf613fd2c9ec63ad1ae04718586abd9607903884824e5e0e07ae68a2f924` |

## 2026-12-28 · Android 后台通知版

- 14:59:50 在 PJX110 保留数据覆盖安装四架构 Release。15:03:02 在当前站点 `releases/1798426418773324740` 内原子替换 [Ripple.apk](https://www.stupidxp.icu/ripple/downloads/Ripple.apk)，未切换 `current`，未复制站点或保留本次更新的旧 APK。已清理上传临时文件。此次未修改 Windows 下载、网页、Nginx、IM 服务或数据库。
- 手机实装 APK、官网回读文件与 `Builds/Android/Ripple.apk` 一致，大小为 69,444,640 字节，SHA-256 为 `ac076e1db477a4670f63669c2fca3e5ae944c7200630732ce368eff1200b5a27`。服务器端核对其余文件和符号链接未变。
- 公网 HTTPS 完整回读三个下载包和十个静态文件，均与本机逐字节相同。`/ripple` 返回 301 并指向 `/ripple/`，`/salary/` 返回 200。Chrome 验证 360 和 1440 像素宽度下主页、下载按钮、二维码显示、源码与备案入口。

## 2026-12-28 · Roy 空间三端共享通信核心发布

- 10:53:39 将 `/var/www/roy-space/current` 原子切换到 `releases/1798426418773324740`。仅替换[三个下载文件](https://www.stupidxp.icu/ripple/#downloads)，保留上版 `releases/1798376069712674300` 供[回退](Website.md)。原有十个静态文件、两个符号链接和下载地址不变。此次没有修改 Nginx、通信服务或数据库。
- 切换前后分别核对版本和 SHA-256。三个安装文件经公网 HTTPS 完整回读，与本机逐字节相同。CLI 首次并行下载时连接提前关闭，单独重试成功。另逐一回读十个静态文件，`/ripple` 返回 301 并指向 `/ripple/`，`/salary/` 返回 200。Chrome 在 360 和 1440 像素宽度检查主页、下载入口、备案与源码链接。二维码解码指向下载区。
- 本版 APK 含 CLI 接入后重构的共享代码，签名与之前一致。10:57:45 在 PJX110 保留数据覆盖安装，回读 APK 摘要与官网一致。首次安装时间未变，系统通知权限已授予。Windows 桌面 ZIP 包含 x64 程序、README、LICENSE 和第三方声明。对外的命令行下载仍为独立邮箱版，仓库内同步更新 `Builds/Windows/ripple-cli.exe` 与 `Builds/Windows/ripple-server.exe`，这两个文件不在官网下载区。

| 下载文件 | SHA-256 |
| --- | --- |
| `Ripple.apk` | `7cba9b1d8f96ab3c93e15b8e4dfd0968b482294c6e4e3590e5183f8960fb3dc1` |
| `RippleDesktop.zip` | `232b7cdce534a7833e4f3b45f14e662669e16c35594c11a8ef2c9098bcf05691` |
| `ripple-email.exe` | `c85850441a098f4e9d6a5aa0a56b54dacc669d328a1f979438c035090dcceb16` |

## 2026-12-28 · 群管理、逐条已读与 Android 后台来电

- 10:30:27 原子替换 `ripple-email.service` 程序并重启。已核对运行文件 SHA-256 为 `e77144861be445d7f0c3456aca66a5aa383921ce4353be792fb1d955f6f8e511`。保留手动启动方式。7444 正常监听，7443 关闭，`ripple-turn` 运行中，3478 的 TCP 和 UDP 监听正常。
- 升级前在主机 `/var/backups/ripple/before-group-management-20261228-102808/` 保存旧程序、正式库逻辑备份、附件归档、升级脚本与摘要。已核对归档、全部原表和附件逐文件摘要。应用 0015，运行账号对申请表仅有 SELECT、INSERT、DELETE，对已读表仅有 SELECT、INSERT。原 21 张表行数未变，已有群仍开放。切换后已核对附件目录锁及已发布对象的存在和大小。
- Linux 服务端 29 项、协议 8 项与分帧 7 项通过。临时实例使用回环端口 17445，未占用正式附件目录。Android、Windows CLI 和桌面三种平台标识在回环和公网均通过 TLS 1.3、Hello、Ping 及 15 项未登录拒绝检查。临时服务和上传暂存已清理。未使用线上账号收发消息、发信或进行通话。
- 10:30:50 覆盖安装四架构 Release 到 PJX110，签名与原安装包一致，首次安装时间未变。手机回读的 APK SHA-256 与本机一致，为 `c590b98b2121c4a5032984ba8efe74216db45c8a149ddce39fe5b43ea3f3ba59`。未变更通知权限、官网或下载区。

## 2026-12-27 · Roy 空间下载更新

- 20:54:39 将 `/var/www/roy-space/current` 原子切换到 `releases/1798376069712674300`，保留上一版 `releases/1798367901925736000` 供回退。仅替换[下载区](https://www.stupidxp.icu/ripple/#downloads)的三个文件，保留原有链接和 Nginx 配置。回退步骤见[网站说明](Website.md)。
- 经公网 HTTPS 回读十个静态文件和三个完整下载文件，与本地逐一核对一致。`/ripple` 跳转后和 `/salary/` 均返回 200。APK 与 PJX110 上 20:48:51 覆盖安装的四架构 Release 一致。

| 发布物 | SHA-256 |
| --- | --- |
| `Ripple.apk` | `06b91fb4e70b370f71c14f3793194fe5f4a19e505d381a2101c8ac2c9133c200` |
| `RippleDesktop.zip` | `da91f0b062b08041fc244c663d5163a3dd338a6100853187065afb311f7a6c45` |
| `ripple-email.exe` | `d30c6190eb4296f0c6b2161dd1aa41d4161bc358e3227ec5b8ba75dbe81ab406` |

## 2026-12-27 · 群聊媒体

- 20:27:05 切换 `ripple-email.service`，已核对运行程序 SHA-256 为 `69a82ef3c8bf594f5697a5504058775111c3091647025443f3ebd90b38d04607`。旧程序的校验副本在 `/var/backups/ripple/before-group-media-20261227-202638/ripple-server`。未修改库表、账号、文件或邮件配置，保留原手动启动方式。
- Linux 目标实跑服务端 29 项、协议 8 项、分帧 7 项。切换前通过回环端口预检，切换后 Android、CLI、Windows 桌面分别经公网 7444 通过 TLS 1.3、Hello、Ping 和 11 个未鉴权请求拒绝检查。7443 无监听，TURN 保持运行。临时服务已停，上传暂存已移除。
- 媒体发送、下载和成员变动验证使用隔离库，未向正式账号发消息。当时仅更新 RPC 服务，下载包在 20:54 另行更新。

## 2026-12-27 · Roy 空间与涟音官网

- 18:38:24 原子切换 `/var/www/roy-space/current` 到 `releases/1798367901925736000`，保留旧版 `releases/1793946141867767714` 和原有站点链接。未改 Nginx 配置。发布和回退见[网站说明](Website.md)。
- [Roy 空间](https://www.stupidxp.icu/)、[涟音下载](https://www.stupidxp.icu/ripple)和原工资看板经 HTTPS 访问均返回 200，`/ripple` 跳转到 `/ripple/`。两个页面在 320 至 1440 像素的九种视口下通过布局与入口检查，备案号保留。十个静态文件和三个下载文件经公网回读，与本地逐一一致。

| 发布物 | SHA-256 |
| --- | --- |
| `Ripple.apk` | `bf3672b615d9a365d5a3fa54188848d6fcf91004a864db7404de1c1c1f12f348` |
| `RippleDesktop.zip` | `57a2fbe032adeb0e32473a99cef2a7b3807f23abaeeeb43b551d2a643adc6dd4` |
| `ripple-email.exe` | `36de4b7d48f89ec4408378f97ce24c1b79a1562df8829dba09213d9989f7455e` |

## 2026-12-27 · 公开个签和邮箱查询

- 18:16:13 更新 `ripple-email.service`，运行文件 SHA-256 为 `7d2955055129ee90f787cbe073bd110a4074b171c31521afd46a2949fd02ea7b`。复用现有表和账号。回滚目录 `/var/backups/ripple/before-bio-20261227-181500/` 保存旧程序、正式库和附件，已校验。
- 服务器执行 29 项服务端、8 项协议和 7 项分帧测试。回环端口 17445 预检通过后更新 7444，三种设备标识分别通过公网 TLS 1.3、Hello、Ping 与 9 项未登录拒绝检查。TURN 服务正常，7443 无监听。资料写入、查询及申请仅在隔离环境验证，未操作线上账号或发送邮件。

## 2026-12-27 · 临时 TURN 凭据及中继

- 02:18:36 更新 `ripple-email.service`，运行文件 SHA-256 为 `6c222afc311624afe0c0668d3299f791b5027c1206271368cae34997dd19be51`。先在 127.0.0.1:17445 预检，再切换 7444。7443 无监听，未改数据库。29 项服务端、6 项协议与 7 项分帧 Linux 测试通过。公网三种设备标识的 TLS 1.3、Hello、Ping 和 13 项未登录拒绝均通过。
- `ripple-turn.service` 使用独立动态用户，运行从 [Coturn 4.19.2](https://github.com/coturn/coturn/releases/tag/4.19.2) 编译的 `/opt/ripple-turn/turnserver`。凭据在主机上生成，位于仅 root 可读的 `/etc/ripple-turn`，服务通过 systemd 获取副本。`ripple-email.service.d/95-turn.conf` 配置 STUN、TURN UDP 和 TURN TCP。两项服务为手动启动，重启主机后检查并执行 `sudo systemctl start ripple-turn ripple-email`。
- **公网验证**　用户在腾讯云防火墙放行 [UDP 和 TCP 3478、UDP 49160–49200](Calls.md#部署-turn)。17:08 公网两种传输的 STUN 均返回有效响应。分别用短期凭据从 Windows 验证 TURN 分配、权限以及与外部 UDP 端点双向传输成功。强制 WebView2 双端走公网中继，使用独立进程及每次新签发的临时凭据，UDP 语音、UDP 视频、TCP 语音、TCP 视频四项均确认双向收到音频，视频项确认双向解码。此前同一进程复用测试凭据连续拨打时，部分测试未收到中继候选，尤其 UDP 的第二通，具体原因未定位。用户确认手机蜂窝网络与 Windows 实测接通，未采集该次通话选中的 ICE 地址对。未修改服务器配置。
- 如需停用中继，移走 `95-turn.conf`，执行 `systemctl daemon-reload`、重启 `ripple-email`、停止 `ripple-turn`，撤销为中继单独添加的防火墙规则。需要回退主程序时使用 `/var/backups/ripple/before-turn-20261227-021758/ripple-server`，先停止签发中继凭据。无数据库回滚步骤。

## 2026-12-26 23:15 · 通话和私有备注

- `ripple-email.service` 在 23:15:35 切换到 `3a3450ac741ac0a6cf02f67a55ab3f355984e9724b3c4cbe6ad1d5e6e253e4e2`，复核运行进程摘要、端口 7444 监听和 7443 关闭。没有更改手动启动方式或防火墙。
- `/var/backups/ripple/before-calls-20261226-231531/` 保存旧程序、数据库逻辑备份和 0014，已核验程序摘要和压缩包。迁移保留所有原字段，为关系双方分别增加备注。回滚程序时保留新增列及用户数据。
- 服务器执行 26 项服务端测试、5 项协议测试、7 项帧测试。切换前仅绑定回环地址预检。切换后通过 Android、Windows CLI、Windows 桌面三种设备标识的公网 TLS 1.3、Hello、Ping 和每端 13 项未认证拒绝检查。未发送邮件或呼叫真实用户。

## 2026-12-26 21:01 · 独立桌面会话

- 21:01:05 正式 `ripple-email.service` 切换到 SHA-256 `64a9659bd180bd79c2f46b8bc6a7509bcc2b3e199d5f458dac5cd2ecf0d5fd44`。已核对运行进程及监听状态。7444 开放，7443 关闭。沿用手动启动设置，机器重启后需要手动恢复服务。
- 升级前检查 MySQL 8.4.11 约束名。在 `/var/backups/ripple/before-desktop-20261226-210042/` 保存旧程序、完整逻辑备份和迁移脚本，校验摘要及压缩包。应用 0013 后复核 `platform IN (1,2,3)`。未清空会话或改写账号。若程序异常可恢复此目录旧程序并重启，保留扩展后的约束，避免丢失升级后的数据。
- 30 项 Linux 测试通过。候选服务在回环端口以桌面身份通过预检。公网三种平台各完成 TLS 1.3、Hello、Ping 和 8 项未登录请求拒绝检查。真实登录替换与草稿验证仅用隔离库和本地邮件桩。

## 2026-12-26 19:59 · 双方私聊清空

- `ripple-email.service` 于 19:59:51 更新，运行程序 SHA-256 为 `ec3e4d950f50eb9e037825b1a12f89aa3afed8b3b44363396531d5716d7365aa`。原程序备份在 `/var/backups/ripple/before-clear-20261226-195821/`。沿用 0012 和现有授权，无数据库迁移。
- 29 项 Linux 测试通过。候选服务与公网 7444 均通过 TLS 1.3、Hello、Ping 和 9 项未认证拒绝，包含 `ClearPrivateHistory`。7443 无监听。清除历史、并发到达、重试和已删除附件的拒绝下载仅使用本地隔离测试库验证。

## 2026-12-26 19:25 · 机器人回传附件

- `ripple-email.service` 于 19:25:45 更新。运行程序 SHA-256 为 `e4466bdfb7837cb35b78fd2b642ba36af6a025684524fcab3429224614ccc969`。前一版仅程序备份在 `/var/backups/ripple/before-echo-20261226-192536/`，数据库仍为 0012。服务手动启动，重启云主机后需检查。
- 机器人回复引用原上传。读取前校验消息可见性和附件引用，并校验当前用户是原上传者。隔离库实测发送者下载成功且摘要一致，其他账号拒绝访问。提供方接收稳定消息 ID 并可返回错误。未接入外部模型。
- 云主机重复运行 29 项测试，通过本机候选端口检查和公网 7444 的 TLS 1.3、Hello、Ping 及 8 项未登录拒绝检查。运行摘要与候选版本相同，7443 仍关闭。无生产发信或代用户登录。

## 2026-12-26 19:10 · 会话同步与 Ripple Bot

- `ripple-email.service` 在 19:10:53 更新，运行文件 SHA-256 为 `6fd49fcaec093938b51fd588b4a46f42fa47c55d031955cd1c08cacf036a2f44`。服务仍为手动启动，公网 TCP 7444，7443 无监听。
- 迁移前在 `/var/backups/ripple/before-dialogs-20261226-190925/` 保留原程序、完整逻辑备份和本次 SQL。校验旧程序、候选程序、迁移脚本及压缩包，应用 0012。所有既有账号已补入机器人联系人，消息和文件总数未变。运行账号仅新增 `ripple_dialogs` 的 SELECT、INSERT、UPDATE。
- 云主机通过服务端 17 项、协议库 5 项和分帧 7 项测试。候选服务在 127.0.0.1:17445 验证后停止。公网替换后核对运行摘要、TLS 1.3、Hello、Ping 和 8 项未登录拒绝（含 `SyncDialogs`）。登录后的功能回归使用本地隔离库与邮件桩，未使用任何正式用户凭证。
- 回退二进制时保留新表与账号记录。旧版 CLI 不识别机器人 ID，应配套升级客户端。旧程序运行期间注册的用户需要核对联系人锁和机器人关系，避免重复执行整份迁移。

## 2026-12-26 15:59 · 资料更新修复

- 已更新 `ripple-email.service` 的运行程序，SHA-256 为 `8e98bf99798323259a228e9e8d1c5c983ec1ec8e8d4c1120501615e8c42f84e4`。替换前的程序备份在主机 `/var/backups/ripple/before-profile-lock-20261226-155842/`。本次不改库表、权限、附件或邮件配置。主机重启后仍需手动启动服务。
- 原程序使用 `FOR UPDATE` 读取只有 SELECT、INSERT 权限的账号表，触发 MySQL 1142。改为在账号表检查身份并持有共享锁，在资料表用插入或无变更的重复键更新串行化首次及后续编辑。账号表权限保持不变。
- 隔离 MySQL 按生产表级权限复现旧程序失败，新程序的昵称、头像、幂等及社交回归通过。Linux 服务测试 15 项通过。替换前回环和替换后公网均验证 TLS、Hello、Ping 和未登录拒绝。运行摘要一致，用户实测改昵称、换头像后，资料操作累计成功两次，权限错误计数未再增加。

## 2026-12-26 13:12 · 正式账号上线

- `ripple-email.service` 监听 TCP 7444，沿用[公网 IPv4 覆盖配置](../Server/deploy/ripple-email.service.d/90-public-ipv4.conf)。服务已启动，仍需在主机重启后手动执行 `sudo systemctl start ripple-email`。
- `ripple-demo.service` 已停止且禁用自启，确认 TCP 7443 无监听。旧数据库与附件保留，不再由客户端访问。本轮未调整云防火墙，原有 7443 放行规则可能仍存在。
- 运行程序为 `/opt/ripple/ripple-server`，SHA-256 为 `ca28db099920c536e7164f684067354fe7606b9b7dab345ba0e15aa08437df8b`。更换前将原程序和正式库备份至主机 `/var/backups/ripple/before-0011-20261226-131147/`，已核对归档完整性。
- 在已应用 0010 的正式库追加 0011，按[数据库说明](Database.md#初始化与启动)授予新表所需权限。候选版本先在回环测试，替换后核对运行程序摘要、账号和业务数据计数、发信限流计数。
- 外部验证覆盖 TLS 1.3、Hello、Ping、个人和群资料能力、未登录请求拒绝。未在生产环境注册、修改资料或发送邮件。邮件上限仍为累计 100 次尝试，详见[邮件说明](Email.md#累计发送上限)。

## 维护与回退

用 `systemctl is-active ripple-email`、`ss -ltn 'sport = :7444'` 和[连接探测](Connection.md)核对运行状态。正式库和附件目录必须成对维护，避免输出服务环境变量或会话数据。新版本上线前备份程序、数据库和附件，保管好已有密钥。

若需回退，先核对当前写入及备份版本。跨 RL 与原协议边界时，服务端、配置、业务库、附件和客户端必须对应同一协议，不能只替换程序。停止写入后单独保留现网数据，核实程序属主和权限，恢复后检查连接与主要功能。累计发信计数保留当前值。无需恢复已关闭的 7443。
