# Roy 空间与涟音官网

[Website/](../Website/) 存放公开静态页面。首页保留 Roy 空间原有项目、薪资工具入口及交互，增加涟音入口。[涟音官网](https://www.stupidxp.icu/ripple) 介绍客户端、下载与自建服务。首屏和下载区链接到[涟音网页版](https://www.stupidxp.icu/ripple/web/)。聊天入口由独立的 [Web 构建](../Client_Web/README.md)提供，登录和消息走同源 WSS。

## 网页版入口

将 `Client_Web/dist/` 中的六个静态文件发布到 `ripple/web/`。仅发布构建结果，测试代理、依赖、源码、配置与证书均不进入站点根目录。使用 [Nginx 片段](../Server/deploy/ripple-web.conf)将 `/ripple/web/rpc` 转发到本机的 Rust TLS 端口，同时在服务单元启用 [Web 来源](../Server/deploy/ripple-email.service.d/97-web.conf)。每次整站发布都要保留此目录和反代。先检查 HTTPS、WSS 握手、心跳、未鉴权请求和跨源拒绝，再开放入口。原生包仍可独立更新。

## 文件布局

将 `Website/` 的内容放在站点根目录，将下面九个已验证的 Git LFS 实体文件复制到 `ripple/downloads/`。不要发布 LFS 指针。保留 `/ripple` 到 `/ripple/` 的目录跳转，以便浏览器正确解析相对链接。

| 来源 | 站内路径 |
| --- | --- |
| `Builds/Android/Ripple.apk` | `/ripple/downloads/Ripple.apk` |
| `Builds/Android/Ripple-arm64-v8a.apk` | `/ripple/downloads/Ripple-arm64-v8a.apk` |
| `Builds/Android/Ripple-armeabi-v7a.apk` | `/ripple/downloads/Ripple-armeabi-v7a.apk` |
| `Builds/Android/Ripple-x86_64.apk` | `/ripple/downloads/Ripple-x86_64.apk` |
| `Builds/Android/Ripple-x86.apk` | `/ripple/downloads/Ripple-x86.apk` |
| `Builds/Windows/RippleDesktop.zip` | `/ripple/downloads/RippleDesktop.zip` |
| `Builds/Windows/ripple-email.exe` | `/ripple/downloads/ripple-email.exe` |
| `Builds/Linux/Ripple-CLI-Linux-x86_64.tar.gz` | `/ripple/downloads/Ripple-CLI-Linux-x86_64.tar.gz` |
| `Builds/Linux/Ripple-Desktop-Linux-x86_64.tar.gz` | `/ripple/downloads/Ripple-Desktop-Linux-x86_64.tar.gz` |

二维码 `ripple/mobile.svg` 指向官网下载区，发布新版本无需重新生成。未发布平台使用“开发中...”文案，不提供占位下载链接。两个页脚都保留工信部备案入口和原备案号。演示会话、头像和插图均为静态示例。

## 原地更新下载区

Android 使用[完整 Release 校验](Android.md)生成的五个独立安装包。原地址 `Ripple.apk` 始终提供兼容包，页面建议不确定架构时选择它。四个架构包均可单独安装。更新时核对下载区的五个链接和文件大小，MiB 按字节数除以 1,048,576 后保留两位小数。

保持 `current` 的指向不变。上传前核对线上文件及目标版本，在同一目录写入临时文件，核对大小、权限和 SHA-256 后逐个原子替换。先更新安装包，再按需替换样式和页面，最后清理临时文件。按本次要求不复制站点或保留旧包。核对其他文件和符号链接未变，再从公网完整下载并与本机发布物比对。真机安装的 APK 应与同架构的官网下载包及 `Builds/Android/` 中的同名文件一致。

先用五个原生平台标识验证服务端的 Layer 1 与 Layer 2 连接，单独核对 Web 的 WSS 握手，再发布有变动的下载文件与页面。下载区只保留平台、最低系统要求、选包说明和下载操作，不放升级、协议版本或旧账号提示。Windows 和 Linux 下载按钮的可见大小和无障碍标签须一致。Linux 终端包用 [打包脚本](../Client_Linux/package.py) 生成后复制到 `Builds/Linux/`，验证解压后的两个程序可执行。按 [GTK 说明](../Client_Linux/desktop/README.md)构建 Linux 桌面包，解压在 `Ripple-Desktop` 目录运行 `./ripple-desktop`，再检查按用户安装后的菜单入口。

## 整站发布与回滚

1. 在站点现有 `releases/` 下新建独立版本，复制当前站点并保留原有符号链接。仅覆盖上面的发布文件和静态资源，不复制工作区、私有配置或调试文件。
2. 将文件与本地发布物逐一比对 SHA-256。确认 `current` 仍指向准备发布时记录的旧版本，用同一文件系统上的符号链接原子替换 `current`。保留旧版本用于回滚。
3. 从公网访问首页、涟音入口和原有工具，检查手机及桌面宽度、备案链接、开源链接、二维码和下载锚点。通过 HTTPS 下载九个文件并与本地实体文件分别比对 SHA-256。
4. 如需回退，将 `current` 原子切回上一个版本，重新检查站点入口。网站切换不涉及 IM 服务及数据库。实际版本见[部署记录](Deployment.md)。
