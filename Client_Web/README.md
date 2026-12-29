# 涟音网页版

[打开网页版](https://www.stupidxp.icu/ripple/web/)并使用已有账号的邮箱和密码登录。需要支持 Web Crypto、IndexedDB、Web Locks 和 WebSocket 的现代浏览器。一个浏览器配置文件只打开一个涟音标签页。

## 功能与边界

- 支持会话列表、好友加密文字、已有群聊、Ripple Bot、可见消息已读、会话搜索和当前聊天已加载内容的查找。好友聊天可以发送输入状态，也能看到对方正在输入、录音或录制视频。Bot 思考状态来自服务器。
- 注册、重设密码、联系人和群管理、附件收发与通话仍使用原生客户端。群聊与 Bot 消息由服务端处理，未采用好友私聊的端到端加密。
- Web 的平台编号为 6。六种平台共用五个登录名额。同一账号换浏览器登录会替换上一个 Web 会话。关闭标签页会保留登录，联网退出才能立即释放名额。
- 浏览器使用独立的私聊设备密钥，只能解密加入设备列表后为它封装的消息。刷新页面可继续使用本地密钥。退出或清除站点数据后，重新登录会产生新密钥。
- 会话和设备密钥保存在同一条加密记录内，包装密钥为不可导出的浏览器密钥。站内脚本仍能使用这些密钥，必须同时保护同源站点与发布环境。应用不持久化密码，浏览器密码管理器由用户控制。

## 构建与测试

使用 Node.js 22 以上版本。以下命令在仓库根目录执行，需要已构建的 Release 版 `rlc`，也可用 `RIPPLE_RLC` 指定编译器。构建直接读取 [RL 定义](../Protocol/ripple/v1/)，生成目录 `.generated/` 和 `dist/` 不提交。

```powershell
npm.cmd --prefix Client_Web ci
npm.cmd --prefix Client_Web run build
npm.cmd --prefix Client_Web test
```

Windows 联调需要 Python、Playwright、Chrome、OpenSSL、本机 MySQL 8.4 工具和 `target/release/` 下的服务端、RL 编译器和 Windows CLI。按机器上的实际位置替换 MySQL 工具路径。每个用例都创建独立数据库、短期证书和浏览器配置，使用本地模拟服务。

```powershell
python -B Client_Web/tests/interop.py --mysql-bin .local/mysql-8.4.13-winx64/bin --binaries target/release
python -B Client_Web/tests/browser.py --mysql-bin .local/mysql-8.4.13-winx64/bin --binaries target/release
python -B Client_Web/tests/recovery.py --mysql-bin .local/mysql-8.4.13-winx64/bin --binaries target/release
```

## 传输与发布

浏览器从 HTTPS 站点加载静态资源，使用同源 `/ripple/web/rpc` 的 WSS 连接，子协议为 `ripple.rl`。每条二进制消息携带一个 RL 帧体。Rust 统一校验来源、平台、Layer 和登录授权，使用与原生客户端相同的业务分派。详细约定见[连接与联调](../Docs/Connection.md)。

本机测试使用 [gateway.mjs](gateway.mjs) 提供仅回环可用的 HTTPS 代理。正式站点使用 [Nginx 配置](../Server/deploy/ripple-web.conf)，上游 TLS 证书名称和 CA 路径必须与部署环境匹配。按[官网发布说明](../Docs/Website.md)部署静态资源与入口。
