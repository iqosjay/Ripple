# 涟音 iOS 客户端技术调研

2026-12-26 确认未来 iOS 客户端采用 **Swift + UIKit**。本轮只做技术调研，尚未开始开发，也没有 iOS 真机性能数据。最低系统版本、列表实现和核心桥接方式留待立项时确定。

## 页面与导航

建议用 Swift 直接创建 `UIViewController` 子类，用 `UINavigationController` 维护页面栈。点进会话时只传会话标识和数据依赖。控制器可以先创建，等 UIKit 首次需要视图时再通过 `loadView()` 构造界面。返回手势和导航栏先用 UIKit 自带的行为。参见 Apple 的[导航控制器说明](https://developer.apple.com/library/archive/documentation/WindowsViews/Conceptual/ViewControllerCatalog/Chapters/NavigationControllers.html)和[控制器视图生命周期](https://developer.apple.com/library/archive/featuredarticles/ViewControllerPGforiPhoneOS/DefiningYourSubclass.html)。

Android 的 `VirtualActivity` 让一个宿主承载多个应用内页面。iOS 可以直接用上述导航栈表达同一交互，无需额外复刻 Android 的虚拟页面框架。衡量进入聊天的开销时，分别记录控制器初始化、首批数据准备、布局和首帧绘制。

## 聊天列表建议

- 首版优先评估 `UICollectionView`。复用消息行，按消息身份增量更新，把图片解码与数据准备移出主线程。滚出可见区后取消不再需要的工作。可参考 Apple 的[列表性能实践](https://developer.apple.com/videos/play/wwdc2021/10252/)。
- 进入聊天先绑定本地可用内容，转场期间合并后续变更。重进时用账号、会话、消息 ID 和屏幕偏移恢复阅读位置。删除锚点消息时寻找邻近的可见消息。
- 键盘弹出时，若位于末尾则保持最后一条消息到底边的间距。阅读历史时维持原有阅读锚点。输入法与表情面板共享底部占位。评估 [UIKeyboardLayoutGuide](https://developer.apple.com/documentation/uikit/adjusting-your-layout-with-keyboard-layout-guide) 时同时测浮动键盘、硬件键盘与交互式收起。
- 按[项目架构方向](../AGENTS.md)保留原生界面与系统集成。未来共享 Rust 核心负责 RPC、会话、同步和本地存储，尚未启动该迁移。

## Telegram iOS 源码依据

查阅 [TelegramMessenger/Telegram-iOS](https://github.com/TelegramMessenger/Telegram-iOS/tree/4334a025cfdfcbf10ed5d98d5f07914797e7c19f)，下列链接固定到同一次提交，描述的是该源码快照。

| 入口 | 观察结果 |
| --- | --- |
| [NavigateToChatController.swift](https://github.com/TelegramMessenger/Telegram-iOS/blob/4334a025cfdfcbf10ed5d98d5f07914797e7c19f/submodules/TelegramUI/Sources/NavigateToChatController.swift#L158) | 检查栈内匹配的聊天控制器，按场景复用、创建并压栈或替换。新建流程在[第 322 行附近](https://github.com/TelegramMessenger/Telegram-iOS/blob/4334a025cfdfcbf10ed5d98d5f07914797e7c19f/submodules/TelegramUI/Sources/NavigateToChatController.swift#L322)。 |
| [NavigationController.swift](https://github.com/TelegramMessenger/Telegram-iOS/blob/4334a025cfdfcbf10ed5d98d5f07914797e7c19f/submodules/Display/Source/Navigation/NavigationController.swift#L154) 与 [ViewController.swift](https://github.com/TelegramMessenger/Telegram-iOS/blob/4334a025cfdfcbf10ed5d98d5f07914797e7c19f/submodules/Display/Source/ViewController.swift#L86) | 在 UIKit 的导航控制器和视图控制器上封装自己的导航、布局与节点加载。 |
| [ChatController.swift](https://github.com/TelegramMessenger/Telegram-iOS/blob/4334a025cfdfcbf10ed5d98d5f07914797e7c19f/submodules/TelegramUI/Sources/ChatController.swift#L253) 与 [ChatControllerNode.swift](https://github.com/TelegramMessenger/Telegram-iOS/blob/4334a025cfdfcbf10ed5d98d5f07914797e7c19f/submodules/TelegramUI/Sources/ChatControllerNode.swift#L1007) | 聊天控制器使用 Swift，显示节点组织输入区和历史列表，常规聊天采用从底部排列的历史。 |
| [ChatHistoryListNode.swift](https://github.com/TelegramMessenger/Telegram-iOS/blob/4334a025cfdfcbf10ed5d98d5f07914797e7c19f/submodules/TelegramUI/Sources/ChatHistoryListNode.swift#L1218) 与 [CoreList 设计记录](https://github.com/TelegramMessenger/Telegram-iOS/blob/4334a025cfdfcbf10ed5d98d5f07914797e7c19f/docs/chat/corelist-chat-history-backend.md) | 常规倒置聊天历史使用基于 UIKit 的 `CoreVirtualListView`。其他场景也可走 `ListViewImpl`。重点可参考高度变化补偿、底部对齐和锚点保持。 |

Telegram [于 2018 年 10 月用 Swift 客户端替换旧的 Objective-C 版本](https://telegram.org/blog/telegram-x)。当前代码中仍有 Objective-C 实现的 [MtProtoKit](https://github.com/TelegramMessenger/Telegram-iOS/blob/4334a025cfdfcbf10ed5d98d5f07914797e7c19f/submodules/MtProtoKit/Sources/MTProto.m) 和[部分图片编辑组件](https://github.com/TelegramMessenger/Telegram-iOS/blob/4334a025cfdfcbf10ed5d98d5f07914797e7c19f/submodules/LegacyComponents/Sources/TGPhotoEditorController.m)。仓库中保留某种语言无法证明它在相同工作负载下更快。

## 性能判断

Swift 能在编译期确定部分调用目标，有利于内联。动态派发、引用计数、内存分配、值复制和跨语言桥接的成本随实际代码而变。参见 Apple 的 [Explore Swift performance](https://developer.apple.com/videos/play/wwdc2024/10217/)。新旧客户端整套实现的差距不能换算成 Swift 相对 Objective-C 的固定加速百分比。

立项后，在同一台真机的优化构建中回放相同的本地消息，排除网络时间。分别测量首次进入、再次进入、键盘切换、连续滚动和新消息到达。记录点击到首帧、收到消息到可见、主线程耗时、丢帧及峰值内存，分开报告中位数与 P95。确认瓶颈在列表布局后，再决定是否需要自研列表。
