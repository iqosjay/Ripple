# Android 与 Windows 桌面离线表情

Ripple 使用 [Telegram for Android 的固定版本](https://github.com/TelegramMessenger/Telegram-Android/tree/4a0740dc2a41e53bbb563eee9dafdcf3999bb8d7)。资源来自该版本的 [assets](https://github.com/TelegramMessenger/Telegram-Android/tree/4a0740dc2a41e53bbb563eee9dafdcf3999bb8d7/TMessagesProj/src/main/assets)，与上游逐字节一致。

## Windows 桌面

桌面端在编译时直接引用 Android 的 [表情资源目录](../Client_Android/app/src/main/assets/emoji/)。[索引](../Client_Windows/src/emoji.rs) 保留 8 类、1894 组、3739 个选项的顺序。按完整字素匹配，忽略 VS16，保留 VS15，未知组合交给系统。额外识别双手写法的 36 种握手组合。[EPK3 解码器](../Client_Windows/src/emoji/pack.rs) 读取 64 像素图层、调色板、预测记录和透明遮罩，按编号处理镜像和分层握手。资源嵌入可执行文件。

- [表情面板](../Client_Windows/src/emoji/picker.rs) 支持分区跳转、滚轮和翻页。右键或点小圆点可选变体，回退先收起变体。
- [DirectWrite](../Client_Windows/src/emoji/inline.rs) 给每段匹配的 UTF-16 文本创建独立内联对象，测量和绘制共用尺寸。相邻的重复表情也各占一格。图片按需解码，CPU 和绘图目标分别最多缓存 384 项。
- [聊天输入框](../Client_Windows/src/emoji/editor.rs)使用原生 RichEdit 富文本。[文档适配](../Client_Windows/src/emoji/document.rs)通过 `EM_INSERTIMAGE` 嵌入透明 PNG，每张图以原始 Unicode 字素作为替代文本。选区和删除以图片为单位，复制时用 `tomTextize` 提取原文。草稿和发送读取同步维护的 Unicode 文本，逐个输入肤色和连接符时仍保留原字素。组合输入结束后再匹配表情，未知组合保留系统字形。外部粘贴的文字按纯文本处理。
- 分发 Windows 版本时使用 `tools/rust_notices.py --windows` 生成第三方声明，包含同一套表情的 NOTICE 和 LICENSE。

## Android 使用范围

未点击笑脸时不初始化面板和表情目录，文本可用系统字形显示。首次点击先展开面板，展开后异步加载目录和资源。打开表情面板后，点顶部图标可以跳到人物、动物、饮食、活动、地点、物品、符号和旗帜八个分区。带小三角的项目可长按选肤色，握手可以选择两种不同肤色。单击退格删除选区或前一个字符，长按可连续删除。插入时替换选区，选区落在组合表情内部时扩展到完整边界。

每个聊天页首次展开面板时，[EmojiEntrance](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/emoji/EmojiEntrance.kt) 等首屏可见图标加载完成或确定使用后备字形后，按屏幕坐标从左到右、从上到下逐个弹出。相邻表情间隔 10 ms，单个表情共 160 ms，用 96 ms 从 0 放大到 1.2 倍，再用 64 ms 回到原尺寸。全屏共用一个动画时钟。滚动、切换分类、关闭或回收视图时结束动画。重新打开同一面板和列表复用不重播。

输入框、消息和会话摘要保留 Unicode 文本，复制、草稿和发送都沿用原有文本逻辑。[EmojiText](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/emoji/EmojiText.kt) 只给匹配的字符范围添加显示用的 span。映射忽略 VS16，明确指定文本样式的 VS15 留给系统。[EmojiIcon](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/emoji/EmojiIcon.kt) 直接绘制面板、分类栏和肤色选项的图片。选中分类使用圆角矩形。加载中的图片先预留等宽位置，解码完成后按帧刷新，避免先闪过系统字形。解码失败或未收录时使用系统字形。自定义表情、动画、贴纸和在线表情包不在这个静态资源包内。

## 聊天页面的调用顺序

1. [ChatActivity.createBody](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/ChatActivity.kt) 创建 [ChatComposer](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/composer/ChatComposer.kt)。笑脸按钮调用 `togglePanel()`。
2. [ChatKeyboard.toggle](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/composer/ChatKeyboard.kt) 同步切换图标、预留高度并隐藏输入法。展开后通过 `postOnAnimation(load)` 调度异步读取目录，然后回到主线程创建面板。再次点击调用 `showKeyboard()`。
3. [EmojiPanel](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/emoji/EmojiPanel.kt) 绑定输入框。`EmojiEntrance.start()` 等待首屏图标就绪，`ValueAnimator` 匀速计时，[PopMotion.scale()](../Client_Android/app/src/main/java/com/roy/android/ripple/utils/PopMotion.kt) 计算各项缩放。首页多选工具栏的右侧操作按钮共享同一曲线及计时方式。选择表情走 `choose() → edit() → EmojiEditing.replace()`。

## 文件与来源

- [emoji.pack](../Client_Android/app/src/main/assets/emoji/emoji.pack) 包含 3,606 张 64 × 64 表情及 363 个遮罩。Android 打包配置保留原始 pack 文件，供解码器映射只读文件区间。后台串行解码，最多缓存 384 张图片。
- [compound](../Client_Android/app/src/main/assets/emoji/compound/) 是 12 张原始握手图层。组合左右手可提供 25 种带肤色的握手。另有 108 种朝右的表情复用对应方向的图片进行水平翻转。
- [index.tsv](../Client_Android/app/src/main/assets/emoji/index.tsv) 来自上游 [EmojiData.java](https://github.com/TelegramMessenger/Telegram-Android/blob/4a0740dc2a41e53bbb563eee9dafdcf3999bb8d7/TMessagesProj/src/main/java/org/telegram/messenger/EmojiData.java)。3,739 个可选符号按肤色合并为 1,894 组。每行首列为分区编号，余下各列按「Unicode 文本、图片编号」成对排列。普通图片编号为分区编号乘 4,096 加区内序号，镜像另置第 16 位。负值用来索引握手图层。
- [EmojiPack.java](../Client_Android/app/src/main/java/com/roy/android/ripple/modules/chat/emoji/telegram/EmojiPack.java) 为 [上游解码器](https://github.com/TelegramMessenger/Telegram-Android/blob/4a0740dc2a41e53bbb563eee9dafdcf3999bb8d7/TMessagesProj/src/main/java/org/telegram/messenger/EmojiPack.java) 的随附副本，保留上游代码格式，改动限于包名、资源路径和传入 AssetManager 的构造方式。

[Telegram 官方页面](https://telegram.org/apps#source-code) 将 Android 客户端标为 GNU GPL v2 或更高版本，EmojiData.java 也有同样说明。已随包保留上游 [许可证](../Client_Android/app/src/main/assets/emoji/LICENSE) 和 [来源说明](../Client_Android/app/src/main/assets/emoji/NOTICE.txt)。上游资源目录未见针对图像的单独授权说明，公开分发前仍需核实图像使用权。

## 复现与核对

在项目根目录将上述版本的 Telegram Android 源码放入 .local/telegram-emoji/，至少包含根目录 LICENSE、上述两个 Java 文件、emoji.pack 和 compound 目录。源文件也可以通过 --source 指向另一份本地副本。

~~~powershell
py -3 -B tools/import_telegram_emoji.py --check
~~~

[导入工具](../tools/import_telegram_emoji.py) 校验上游源文件摘要、EPK3 头部、各区图片编号、遮罩引用及数据范围，再比对项目中的解码器、索引和全部图像。去掉 --check 会重写导入文件。此检查不触发 Android 构建，不验证设备绘制或输入法行为。
