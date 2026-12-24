# Ripple v1 通信协议

唯一字段定义位于 [Protocol/ripple/v1](../Protocol/ripple/v1/)。导入根为 `Protocol/`，包为 `ripple.v1`。无 gRPC 依赖。以下规则供 Android、Windows CLI 和 Rust 实现一致的编解码与分派。

## 数据帧

TCP 建立后先做 TLS 1.3 握手。TLS 解密后的流按下列格式连续解析，一条 TLS 记录可以包含多个帧，也可以只含半帧。

| 偏移 | 长度 | 内容 |
| --- | --- | --- |
| 0 | 4 | 无符号大端整数 N，仅计后续 Frame 序列化后的字节数 |
| 4 | N | 一条 Protobuf [Frame](../Protocol/ripple/v1/frame.proto)，不再添加 varint 长度 |

逐字节累积头部，检查 `1 <= N <= 1,048,576` 后再申请空间。收满 N 字节才解析，余下数据继续处理下一帧。长度非法、截断后连接关闭或不可解析的数据不可继续拼接至新连接。写端维护发送偏移。帧长度与 TLS 开销无关。

v1 Ping 示例，版本 1，请求号 1，类型 4，方法为 0，Ping 为空消息。测试向量按字段号顺序编码，解码器不能依赖字段顺序。

```text
00 00 00 08 | 08 01 10 01 18 04 6A 00
```

[Rust 编解码器](../Protocol/rust/src/codec.rs) 与 [Android 编解码器](../Client_Android/lib_core/src/main/cpp/transport/codec.cpp) 采用同一测试向量。[Rust 帧读写](../Protocol/rust/src/frame.rs) 保留完整帧读取任务，Android 在连接级对象里保留读偏移。两端在半帧期间都允许独立发送。协商错误由服务端网关应答，Android 收到不匹配的帧版本时终止连接。

## 分派规则

- `Frame.version` 为主版本，v1 握手使用 1。首个业务请求为 Hello，包含支持版本、设备 ID、平台和客户端版本。选择无交集时返回 UNSUPPORTED_VERSION 并断开。协商值不得提高本地帧上限。
- `type` 与 `packet` 必须匹配。REQUEST 与 RESPONSE 共用非零 `request_id` 和相同 `method`。请求号在同一连接内不复用，断线清理未完成请求。业务重试使用新请求号。
- `method` 必须等于请求或成功响应的 `payload` 字段编号。失败仅设 `Response.error`，保留原请求号和方法。类型不符返回 PROTOCOL，不调用业务处理器。未知方法返回 UNSUPPORTED_METHOD，未知的可选字段按 Protobuf 兼容规则跳过。
- EVENT 为服务端推送，`request_id=0`。PING 与 PONG 共用同一个非零请求号。三者方法号均为 0。可补发的账号事件走 SyncEvent，设备会话失效与通话信令独立推送。
- [错误码](../Protocol/ripple/v1/error.proto) 是机器可读的稳定值。只有可重试错误或连接中断可自动重试，遵守 `retry_after_ms`。客户端将错误码映射至本地化文案。业务权限不足不能触发清空登录态。

## RPC 目录

| 方法号 | 契约 | 功能 |
| --- | --- | --- |
| 10–15 | [auth](../Protocol/ripple/v1/auth.proto) | Hello、发送验证码、登录、恢复、续期、退出 |
| 20–22 | [user](../Protocol/ripple/v1/user.proto) | 我的资料、修改、按 ID 查人 |
| 30–33 | [contact](../Protocol/ripple/v1/contact.proto) | 联系人及申请列表、申请、同意或拒绝、移除 |
| 40–48 | [group](../Protocol/ripple/v1/group.proto) | 创建、资料、群列表、成员、加入、申请列表、审核、退出、解散 |
| 50–51 | [conversation](../Protocol/ripple/v1/conversation.proto) | 会话列表、个人免打扰 |
| 60–62 | [message](../Protocol/ripple/v1/message.proto) | 发送、分页历史、本人删除 |
| 70–72 | [receipt](../Protocol/ripple/v1/receipt.proto) | 批量送达、批量已读、作者查询已读名单 |
| 80–85 | [transfer](../Protocol/ripple/v1/transfer.proto) | 初始化、上传块、查询偏移、完成、取消、下载块 |
| 90–91 | [sync](../Protocol/ripple/v1/sync.proto) | 快照边界、增量事件 |
| 100–102 | [call](../Protocol/ripple/v1/call.proto) | 发起通话、改变通话状态、交换信令 |

### 约定与限制

- 时间戳统一为 UTC Unix 毫秒。业务 UUID 为 16 字节网络顺序 UUIDv4。账号、用户、群 ID 与业务序号取正值，0 用于未指定值或起始游标。
- `operation_id` 在同一账号内标识一次写操作，服务端核对方法与规范化业务参数。相同操作返回原结果，不同参数拒绝。鉴权前以挑战或当前设备为作用域。不能直接以任意 Protobuf 重编码的字节判定业务相同。
- `PageRequest.limit` 与 `GetUpdatesRequest.limit` 缺省 50，最多 256。服务端按完整帧大小提前截页，返回实际进度。单个事件必须能放入一页。v1 保守限制单个序列化消息体不超过 256 KiB，文件内容走分块通道。
- 心跳默认 30 秒，90 秒无对端有效响应重连。连接超时 10 秒，普通 RPC 15 秒。断线重连使用带随机抖动的 1 至 60 秒指数退避，成功后重置。超时不表示业务一定未提交。
- 发布后不得更改编号的语义。废弃字段与枚举值保留原编号和名称，新增字段应允许旧端忽略。破坏兼容的改动新建主版本。

## 无编译检查

在项目根目录运行 `py -3 -B Protocol/tests/check_protocol.py` 或 `python3 -B Protocol/tests/check_protocol.py`。脚本检查当前平面 proto3 子集的类型、导入、编号、RPC 映射、Rust 分派表和示例。Protobuf 编译、两端互通和网络测试需单独验证。参阅 [连接联调](Connection.md)。
