# 涟音 Linux CLI

需要窗口界面时请看 [Ubuntu 桌面版](desktop/README.md)。桌面版和终端使用不同的平台编号，可以同时登录。

Linux x86_64 版与 Windows 共用 [Client_CLI](../Client_CLI/) 和 [Client_Core](../Client_Core/)。在支持 UTF-8 的终端中运行，可通过 SSH 使用，无需桌面或 D-Bus。输入与输出都是终端时使用全屏界面，管道输入使用[行命令](../Client_CLI/README.md)。

## 本地运行

Linux CLI 使用[平台编号 4](../Protocol/ripple/v1/common.rl)。服务端需识别 `LinuxCli`，[会话表](../Server/migrations/mysql/0001_layer1.sql)的 `ripple_sessions_platform` 也须允许 4。仅更新客户端无法连接旧服务。每个平台保留一个登录位置，Windows CLI 和 Linux CLI 可以同时登录。

从仓库根目录构建。需要 Rust、C 编译器、CMake、musl 工具链和 Python 3。使用 WSL 时建议把 Cargo 的构建缓存留在 Linux 文件系统中。

```sh
export CARGO_TARGET_DIR="$HOME/.cache/ripple-linux-cli/target"
rustup target add x86_64-unknown-linux-musl
cargo build --locked --release --target x86_64-unknown-linux-musl -p ripple-cli --bins
python3 -B Client_Linux/package.py
tar -xzf dist/Ripple-CLI-Linux-x86_64.tar.gz -C "$HOME"
cd "$HOME/Ripple-CLI"
```

使用与证书匹配的服务地址和可信 CA。下面的示例需要已在回环地址运行的测试服务及其 CA 文件。

```sh
./ripple-cli probe --server 127.0.0.1:7444 --ca ./ca.pem
./ripple-cli login --server 127.0.0.1:7444 --ca ./ca.pem
```

独立程序 `./ripple-email` 内置正式地址和公开 CA，解压后即可连接[正式服务](../Docs/Deployment.md)。打包脚本仅接受静态链接的 x86_64 Linux ELF。压缩包包括两个可执行文件、[操作说明](Release.txt)和许可证。

## 终端交互

按 F8 进入通知中心，按 D 打开设备与安全。用方向键选择可读取历史的设备，按 Enter 查看并确认申请。原设备核对两边的安全码后才能授权。详见[终端通知与历史同步](../Client_CLI/README.md#通知中心与历史授权)。

- 交互式注册、登录和重设密码时，每输入一个字符都会显示一个星号。退格同步擦除，验证码输入不显示字符。
- 窗口至少需要 41 列、16 行。达到 76 列时左侧为会话列表，右侧为聊天区。窄窗口使用单栏。按 Tab 或 Shift+Tab 在列表和当前聊天间切换焦点，在聊天中按 Esc 回到列表。
- 按 Ctrl+F 用名称、好友 ID 或群号筛选已有会话，Esc 清除搜索。↑↓ 移动选中项，按 Enter 打开。浏览列表不会改变发送对象。在支持鼠标的终端可单击会话打开、单击聊天区继续输入或在各栏滚动滚轮。
- 聊天中 Ctrl+J 换行，Enter 发送，PgUp / PgDn 翻阅记录。只有终端和聊天区都获得焦点时，可见的来信正文才上报已读。
- F1 查看帮助，F2 打开群聊，F3 打开联系人，F4 编辑个人资料和头像，F7 设置语言。终端占用功能键时可在会话列表按 G、C、P、S 打开后四项。详见[语言与个人资料](../Client_CLI/README.md#语言与个人资料)。按 Q 关闭并保留登录状态，按 L 退出登录，按 Enter 确认。详见[全屏会话与聊天](../Client_CLI/README.md#全屏会话与聊天)。
- 私聊按 Ctrl+O，输入或粘贴当前主机上的文件路径，核对后按 Enter 发送。路径单独编辑，不会同步到聊天草稿，也不经过 shell 展开。
- F6 选择附件，S 另存到新文件。支持图形桌面且安装了 `xdg-open` 时，按 Enter、Y 允许用默认应用预览。预览文件使用本机生成的名称，下次预览时清理超过 24 小时的副本。

## 本地数据

| 用途 | 默认目录 | 可指定的根目录 |
| --- | --- | --- |
| 会话和待确认的资料修改 | `~/.local/state/ripple/cli/layer1` | `XDG_STATE_HOME` |
| 每个服务和 CA 对应的本机密钥 | `~/.config/ripple/cli/layer1` | `XDG_CONFIG_HOME` |
| 预览缓存 | `~/.cache/ripple/cli/preview` | `XDG_CACHE_HOME` |

仅采用绝对路径形式的 XDG 变量。使用支持 Unix 权限和文件锁的本机目录，应用创建私有目录和文件时分别使用 0700 和 0600。不要把会话和密钥一起复制到共享目录。掌握两者的进程仍可使用会话。密码不落盘。退出登录后删除对应会话和密钥。

## 回归检查

在 Linux 运行单测，覆盖凭据保存与校验、聊天草稿、文件路径、无桌面预览提示与缓存清理。

```sh
cargo test --locked --release --target x86_64-unknown-linux-musl -p ripple-cli --lib
```

在使用镜像网络的 Windows + WSL 环境中，从项目根目录运行以下联调。先在 Windows 构建本轮服务端、编译器及 CLI，在 WSL 完成上面的 Linux 构建。将 MySQL 路径替换为本机 8.4 的 bin 目录。

```powershell
cargo build --locked -p ripple-server -p rl-compiler -p ripple-cli --bins
python -X utf8 -B Client_CLI/tests/check_linux.py --mysql-bin .local/mysql-8.4.13-winx64/bin
```

脚本启动临时 MySQL、回环 TLS 服务和模拟邮件接收端。WSL 使用临时 HOME 和独立的伪终端。默认发行版为 `Ubuntu-26.04`，可通过 `RIPPLE_TEST_WSL_DISTRO` 修改。若构建目录不同，指定 `RIPPLE_TEST_LINUX_CLI` 为 Linux 内 `ripple-cli` 的绝对路径。
