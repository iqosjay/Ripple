# 涟音 Linux 桌面版

GTK 4 和 PyGObject 负责窗口，独立的 Rust 进程调用 [Client_Core](../../Client_Core/README.md)。两者只通过子进程匿名管道传输本机界面事件和请求。平台 5 与 [Linux CLI](../README.md) 的平台 4 可独立登录。

## 从下载包启动

在 Ubuntu x86_64 桌面或带 WSLg 的 Ubuntu 中，按[使用说明](Release.txt)安装 Python 3、PyGObject 和 GTK 4.8 及以上版本。下载包附带已编译的静态 Rust 程序。在下载目录执行以下命令。

```sh
tar -xzf Ripple-Desktop-Linux-x86_64.tar.gz
cd Ripple-Desktop
./ripple-desktop
```

也可以在解压目录执行 `/usr/bin/python3 -I -B install.py`，安装到当前用户的应用菜单。

## 在 Ubuntu 26.04 构建安装

从仓库根目录执行。需要 Rust、C 编译器、CMake、Python 3、GTK 4.8 或更高版本。使用 WSLg 时可直接在 Windows 桌面显示 GTK 窗口。

```bash
sudo apt-get install gir1.2-gtk-4.0 python3-gi adwaita-icon-theme fonts-noto-cjk fonts-noto-color-emoji
export CARGO_TARGET_DIR="$HOME/.cache/ripple-linux-cli/target"
cargo build --locked --release -p ripple-desktop-linux
python3 -B Client_Linux/desktop/install.py "$CARGO_TARGET_DIR/release/ripple-desktop-linux"
~/.local/bin/ripple-desktop
```

制作官网包需要 musl 工具链。从仓库根目录构建并打包，输出到 `dist/Ripple-Desktop-Linux-x86_64.tar.gz`。

```bash
rustup target add x86_64-unknown-linux-musl
cargo build --locked --release --target x86_64-unknown-linux-musl -p ripple-desktop-linux
python3 -B Client_Linux/package.py --desktop
```

安装程序只写当前用户目录，在应用菜单注册涟音。登录使用邮箱与密码，注册和重设密码使用不同的验证码。左上角头像可编辑资料，右侧加号可添加联系人、创建或加入群聊。在群资料中处理入群申请。Enter 发送，Shift+Enter 换行，Ctrl+F 搜索，Esc 返回。附件另存到新文件，不覆盖现有文件。当前没有内置播放器、音视频通话或托盘常驻。

会话由本机加密保存，状态和密钥分别位于 XDG 状态目录和配置目录内的 `ripple/desktop/layer1`，与 CLI 隔离。可同时读取两处文件的本机账号仍可解密。关闭窗口结束后台进程，下次打开恢复登录。退出登录清理会话。

真人私聊的文字、附件和同步草稿由[共享核心加密](../../Docs/PrivateChats.md)。登录期间会话可恢复，重新使用密码登录会生成新的设备密钥。Linux 桌面可以查看 Android 与 Windows 桌面产生的通话记录。

私聊发件箱与增量同步进度保存在当前登录独立的 `delivery-*.db`，位于上述 XDG 状态目录。发件箱中的正文和原始密封请求均加密保存。「发送中」表示本机正在处理，「已受理」表示服务器已持久化排队，「已发送」表示消息已正式提交。断线或重启后会按原操作标识查询结果。已受理的消息无需手动重发。若显示发送失败，请检查提示后再发。历史回显和撤回标记会核销对应的本地气泡。

打开通知中心可处理好友申请和群主收到的入群申请。在「安全」中选择仍能读取旧私聊的设备发起申请。两边分别打开详情，在原设备上核对安全码并确认授权。授权只覆盖仍可访问的加密消息及其附件，不含草稿。退出登录或同平台换机前，请确认另一个平台的会话仍能读取历史。没有可用设备时无法恢复。

私聊标题下方会短暂显示好友正在输入、录音或录制视频。输入状态只随真实编辑更新，恢复草稿不触发。状态不包含输入内容。Ripple Bot 等待模型回复时显示动态的 `Thinking...`。

## 隔离测试

可先在 Linux 仓库根目录运行 `xvfb-run -a python3 -B Client_Linux/desktop/tests/feedback.py`，独立验证输入状态、失焦、草稿恢复及超时。该测试不连接服务器。

WSL 先在同一目标目录执行 `cargo build --locked -p ripple-desktop-linux`，安装 `xvfb` 和 `xauth`。Windows 侧预先编译同一版本的服务程序和 rlc，准备 MySQL 8.4。下面命令使用临时目录、回环证书、模拟邮件与虚拟显示，要求 WSL 可以访问 Windows 回环地址。

```powershell
$env:RIPPLE_TEST_LINUX_GUI = 'Client_Linux/desktop/tests/smoke.py'
python -B Client_Linux/desktop/tests/loopback.py --mysql-bin .local/mysql-8.4.13-winx64/bin --binaries target/release
```

测试使用 Debug 后端检查注册、重设密码、会话恢复、跨端共存、联系人、群聊审批、收发、已读、草稿和附件。它还核对发送中的本地标识、受理状态、唯一回显、发件箱清理与同步进度。GTK 测试在虚拟显示器上操作表单、联系人搜索、私聊、群聊、窄窗口与退出。Release 后端忽略测试端口及证书覆盖。
