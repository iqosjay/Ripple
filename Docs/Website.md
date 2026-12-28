# Roy 空间与涟音官网

[Website/](../Website/) 存放公开静态页面。首页保留 Roy 空间原有项目、薪资工具入口及交互，增加涟音入口。[涟音官网](https://www.stupidxp.icu/ripple) 介绍客户端、下载与自建服务。静态站点独立于 IM 协议，不提供聊天、登录或账号查询。

## 文件布局

将 `Website/` 的内容放在站点根目录，将下面三个已验证的 Git LFS 实体文件复制到 `ripple/downloads/`。不要发布 LFS 指针。保留 `/ripple` 到 `/ripple/` 的目录跳转，以便浏览器正确解析相对链接。

| 来源 | 站内路径 |
| --- | --- |
| `Builds/Android/Ripple.apk` | `/ripple/downloads/Ripple.apk` |
| `Builds/Windows/RippleDesktop.zip` | `/ripple/downloads/RippleDesktop.zip` |
| `Builds/Windows/ripple-email.exe` | `/ripple/downloads/ripple-email.exe` |

二维码 `ripple/mobile.svg` 指向官网下载区，发布新版本无需重新生成。未发布平台使用“开发中...”文案，不提供占位下载链接。两个页脚都保留工信部备案入口和原备案号。演示会话、头像和插图均为静态示例。

## 仅更新下载包

保持 `current` 的指向和现有页面不变。上传前核对线上文件及目标版本，在同一目录写入临时文件，核对大小、权限和 SHA-256 后原子替换目标下载包。清理临时文件，不复制站点，不为本次更新保留旧包或回退版本。核对其他文件和符号链接未变，再从公网完整下载并与本机发布物比对。Android 实装包、官网下载包与 `Builds/Android/Ripple.apk` 应使用同一份文件。

## 整站发布与回滚

1. 在站点现有 `releases/` 下新建独立版本，复制当前站点并保留原有符号链接。仅覆盖上面的发布文件和静态资源，不复制工作区、私有配置或调试文件。
2. 将文件与本地发布物逐一比对 SHA-256。确认 `current` 仍指向准备发布时记录的旧版本，用同一文件系统上的符号链接原子替换 `current`。保留旧版本用于回滚。
3. 从公网访问首页、涟音入口和原有工具，检查手机及桌面宽度、备案链接、开源链接、二维码和下载锚点。通过 HTTPS 下载三个文件并与本地实体文件分别比对 SHA-256。
4. 如需回退，将 `current` 原子切回上一个版本，重新检查站点入口。网站切换不涉及 IM 服务及数据库。实际版本见[部署记录](Deployment.md)。
