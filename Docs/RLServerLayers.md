# 新版 Layer 1 的服务端处理与伪代码

2026-12-29 · 新系统设计提案 · 配套 [RL 字段级 @since 与样例字节](RLFieldSince.md)。本文用 Rust 风格伪代码描述新服务端，用 Kotlin 示意编译器生成的逻辑。函数名表示职责，未绑定具体数据库或运行框架。

## 1. 从一次跨设备编辑看起

同一账号在 Android 设置性别，随后在 Windows 只修改昵称。两端都用新的 Layer 1。

| 请求 | 发出的 `gender` | 服务端行为 |
| --- | --- | --- |
| Android 设置性别 | `Some("女")` | bit 3 置位，写入 `"女"`，资料版本加一 |
| Windows 只改昵称 | `None` | bit 3 清零，保留已写入的 `"女"`，即使本地快照较旧 |
| 任一端主动清空 | `Some("")` | bit 3 置位，写入空串。其他端重新读取后隐藏性别 |
| 请求同时提交昵称和非法性别 | `Some("A\nB")` | 返回 `InvalidArgument`，两项均不写入，版本不变 |

**一套业务逻辑处理所有请求。** `rlc` 负责协议读写。网关负责建立连接状态，服务层校验业务意图，仓库处理事务。只在某一层引入一个字段时，开发者无需再写一套服务。首版仅支持 Layer 1，未来多层的处理单列在第 6 节。

## 2. 一个连接只选一次 Layer

先约定稳定的初始化格式。外层用 4 字节大端长度加 RL `Frame`，正文建议限制在 1 B 至 1 MiB。第一条请求固定为 `invokeWithLayer(layer, hello)`。初始化所需的外层、设备信息、Hello、确认和初始化错误在后续各层保持可读，避免还没拿到层号就得猜如何解码。

```rust
async fn serve(stream, stop) -> Result<()> {
    let handshake_deadline = now() + HANDSHAKE_TIMEOUT;
    let mut io = accept_tls(stream, handshake_deadline).await?;
    let first = read_initial_frame(&mut io, handshake_deadline).await?;
    let (id, layer, hello) = require_initial_invoke(first)?;
    if !(1..=enabled_max_layer()).contains(&layer) {
        return reply_initial_error_and_close(io, id, UnsupportedVersion).await;
    }
    let device = validate_device_and_version(hello)?;
    let mut c = Connection::bind(io, device, layer, id);
    c.reply(id, hello_response(layer)).await?;

    loop {
        let frame = c.read_next_while_serving_pushes(&stop).await?;
        let id = c.register_fresh_request_id(frame.request_id)?;
        match frame.packet {
            InvokeWithLayer(_) | Request(Hello(_)) => {
                return c.error_and_close(id, Protocol).await;
            }
            Ping(_) => c.pong(id).await?,
            Request(input) => {
                let method = request_method(&input);
                let result = dispatch(&c.session, input).await;
                let reply = match_success_or_error(method, result)?;
                c.send_reply(id, reply).await?;
            }
            _ => return close_protocol_error(),
        }
    }
}
```

- **握手。** 首版 `LAYER=1`，开放上限同样为 1。`enabled_max_layer()` 是服务端当前开放的最高层，须在 `1..=LAYER` 内，便于分批发布和关闭新层。合法新协议首包声明 0、2 或更高时，返回 `UnsupportedVersion` 并断开。无效长度、损坏的信封或无法识别的构造器直接断开。设备和平台验证通过才绑定。握手确认原层号，鉴权按方法进行。客户端校验服务器确认值，重连重新声明。不能默默改层后继续发请求。
- **生命周期。** 连接保存层号、认证主体、能力、请求号集合和发送队列。首包 ID 也要登记。请求与响应共用同一非零请求号，服务器事件用 0。给请求号集合设置上限，到限后要求重连。断开时释放订阅、队列及读写任务。网络故障不表示账号凭据失效。
- **收发。** `read_next_while_serving_pushes` 维护一个未完成的读操作与固定截止时间。推送不能丢弃已读半帧或重置读取期限。一个连接只允许一个写入者。解码必须消费完整帧，不尝试其他版本。首包、空闲与写入均设超时，队列有上限。
- **分派。** 通过编译器生成的 `Request` 解码，再用 `request_method` 得到逻辑方法。未来同一 RPC 若有多个输入 ID，`Method::try_from` 可能只识别最新 ID。成功响应必须匹配方法，错误统一封装。校验身份和能力失败时不进入写事务。

## 3. 编译器为业务代码省下什么

第一版只有一个 `User` 布局。下面假设未来加入第 2 层的只读 `badge`，演示同一个内存对象如何写给不同连接。只发布第 1 层时，生成器直接输出基础分支。Kotlin 用于讲解，项目由 [rlc](../Language/compiler/src/generator.rs) 生成 Rust 代码。

```kotlin
fun writeUser(writer: RLWriter, user: User) {
  val supportsBadge = 2 <= writer.layer
  val id = if (supportsBadge) {
    0xDD965B2E.toInt()
  } else {
    0xFD531B53.toInt()
  }
  val avatar = user.avatar
  val badge = if (supportsBadge) {
    user.badge
  } else {
    null
  }
  var flags = 0
  if (null != avatar) {
    flags = flags or (1 shl 0)
  }
  if (null != badge) {
    flags = flags or (1 shl 1)
  }

  writer.writeInt(id)
  writer.writeInt(flags)
  writer.writeInt(user.userId)
  writer.writeString(user.nickname)
  writer.writeBytes(user.avatarFileId)
  writer.writeLong(user.revision)
  if (null != avatar) {
    writer.writeFileInfo(avatar)
  }
  writer.writeString(user.bio)
  writer.writeString(user.gender)
  if (null != badge) {
    writer.writeString(badge)
  }
}
```

没有修改的字段继续共用原来的读写逻辑。每个记录只为自己的布局变更点生成分支，全局升到第 6 层也不要求为每个对象生成 6 份代码。嵌套对象继续使用连接层。比如 `User` 沿用第 1 层 ID，但内嵌的 `FileInfo` 可能已经有第 2 层字段。

补丁的位号按本次字段是否存在生成。下方是新一代 `UpdateProfileRequest` 的读路径，省略上层帧边界及错误映射。

```rust
if constructor_id != 0x2130ed9e {
    return invalid_record();
}
let flags = reader.read_u32()?;
if flags & !0x0f != 0 {
    return invalid_record();
}
let operation_id = reader.read_bytes()?;
let nickname = optional_value(flags, 0, || reader.read_string())?;
let avatar_file_id = optional_value(flags, 1, || reader.read_bytes())?;
let bio = optional_value(flags, 2, || reader.read_string())?;
let gender = optional_value(flags, 3, || reader.read_string())?;
```

`optional_value` 只在相应位为 1 时取值。bit 3 置位并读取到空字符串必须生成 `Some("")`。解码为 `Request::UpdateProfile` 之后按 `request_method(&request)` 取得逻辑方法，再做响应匹配。新增字段的约束、授权与副作用由下节处理。

## 4. 修改资料、去重与通知

建议新系统只存一份当前资料。用户身份取自已认证会话，客户端只能修改自己的资料。`gender` 默认空字符串，允许只改这一个字段。数据层按账号串行处理写入，同一事务保存新资料、去重记录和待通知事件。

```rust
fn update_profile(session, input) -> Result<User> {
    let uid = session.require_authenticated_user()?;
    let empty = input.nickname.is_none() && input.avatar_file_id.is_none()
        && input.bio.is_none() && input.gender.is_none();
    if !valid_id(&input.operation_id) || empty {
        return Err(InvalidArgument);
    }
    validate_nickname_and_bio_if_present(&input)?;
    if input.gender.as_deref().is_some_and(|text| !valid_gender(text)) {
        return Err(InvalidArgument);
    }
    let key = (uid, "updateProfile", input.operation_id.clone());
    let digest = fingerprint_of_present_fields(&input)?;

    transaction(|tx| {
        let mut profile = tx.lock_or_create_profile(uid)?;
        if let Some(saved) = tx.lookup_operation(&key)? {
            if saved.version != DIGEST_V1 {
                return Err(Internal);
            }
            if saved.digest != digest {
                return Err(IdempotencyMismatch);
            }
            return Ok(profile);
        }
        if let Some(name) = input.nickname {
            profile.nickname = name.trim().to_owned();
        }
        if let Some(bio) = input.bio {
            profile.bio = bio.trim().to_owned();
        }
        if let Some(gender) = input.gender {
            profile.gender = gender.trim().to_owned();
        }
        if let Some(file_id) = input.avatar_file_id {
            profile.set_owned_avatar_or_clear(tx, uid, file_id)?;
        }
        profile.revision = checked_increment(profile.revision)?;
        tx.verify_session_and_permission(session, uid)?;
        tx.save_profile(&profile)?;
        tx.save_digest(key, DIGEST_V1, digest)?;
        tx.enqueue_profile_changed(uid, profile.revision)?;
        Ok(profile)
    })
}
```

### 重试归属与事务

- **客户端。** 待发送任务绑定 `(服务标识, 原账号 ID, 方法, 操作 ID)` 和不可变的原始补丁。服务标识代表一个稳定的业务环境，同一服务的多个后端节点共用它。先完成认证，再严格核对服务与当前账号。网络断线后仅可在同一服务、同一账号下重放。主动退出时取消任务并移除待发资料，换号或切换服务时不得把旧任务交给新会话。异步回调还要检查登录会话代次。即使旧请求已提交，旧回复也不能写入新账号的界面和缓存。
- **服务端。** 账号由认证上下文给出。使用唯一键 `(账号 ID, 逻辑方法名, 操作 ID)`，多服务共库时另加服务标识。换连接只换请求号，重试沿用操作 ID 和原始补丁。同键、同摘要返回当前资料，无第二次更新或新事件。同键、不同摘要返回 `IdempotencyMismatch`。唯一键与事务锁要覆盖两个连接首次同时写入。失败事务全部回滚，事务内只查本地元数据，不等待外部网络。
- **保留期限。** 建议账号存续期间保留成功操作的键、摘要及规则版本，不保存各次补丁明文。注销时清除，内部账号标识不复用。此方案会随编辑次数增加存储量。未来要缩短保留期，必须先有能可靠拒绝过期操作的机制。只删除 A 的摘要会让迟到的 A 覆盖 C 的清空结果。
- **错误顺序。** 先处理帧与编解码错误，再校验身份、方法权限，然后校验操作 ID、补丁是否为空及各字段格式，接着比较摘要。相同操作 ID 携带换行等非法值返回 `InvalidArgument`。合法但不同的原始补丁才返回冲突。仅首次写入检查头像等可变资源的归属，并在提交前确认当前会话仍有效。

**如何比较内容。** 为去重单独生成不可变的内部 RL 记录，与公开 RPC 分开。固定编号 0 昵称、1 头像 ID、2 个签、3 性别。只收集本次存在的字段，按编号递增且每项至多一次。文本取 trim 前的 UTF-8，头像 ID 取原始字节。新字段追加编号，不重排或复用。

```rl
profileEditField slot:uint data:bytes = ProfileEditField;
profileEditIntent fields:Vector<ProfileEditField> = ProfileEditIntent;
```

`fingerprint_of_present_fields` 对生成的 `ProfileEditIntent.encode_to_vec()` 求 SHA-256，规则记为 v1。省略字段没有条目。清空性别有一项 `(3, 空字节串)`。请求号、连接层和网络 RPC 的构造器 ID 均不参与。下例是只提交 `gender="自定义"` 时的摘要输入，供跨语言核对。

```text
850989fe 15c4b51c 01000000 cc7c3844 03000000 09e887aae5ae9ae4b9890000
```

上述 32 字节的 SHA-256 应为 `53946f5fe272d151d8d7d03716a37206a91d703860c3af25baedd541556f3509`。

### 资料变动通知

将下面两种载荷及其 `Event` 分支纳入新 Layer 1。普通通知只带用户 ID 和新版本号。权限变更提示为空，避免把失去权限的对象继续发给接收者。

```rl
profileChanged user_id:int revision:long = ProfileChanged;
profileAccessChanged = ProfileAccessChanged;

event.profileChanged ProfileChanged = Event;
event.profileAccessChanged ProfileAccessChanged = Event;
```

| 通知 | Event 分支 ID | 载荷 ID |
| --- | --- | --- |
| 资料变化 | `b8a68086` | `44975563` |
| 可见范围变化 | `48d1a7b2` | `ee9cd383` |

1. 同一事务写入资料及待通知记录。提交后按当前权限投递。相同账号的多次编辑可合并到最高版本。任务失败可以重试，客户端用 `(user_id, revision)` 去重。重复投递不会重复执行编辑。
2. `profileChanged` 只发给获准读取该资料的接收者，客户端版本落后时再取资料。发起者即使先收到自己的事件，也不能用较旧的 RPC 回复覆盖新版本。
3. 权限授予或撤销时，写入针对受影响接收者的独立 `profileAccessChanged` 通知。即使资料版本不变，也要失效旧视图、取消旧请求、复核访问范围，再按权限读取。拒绝访问时清除对应缓存。登录、重连和重新进入前台时主动核对可见范围及版本，允许提示丢失。切号时清空上一账号的可见资料。
4. 服务端不能撤回已经发出的字节。权限检查放在入队和实际写出前，避免把未发送的私有数据泄露给过期会话。撤权或换号时，客户端还应丢弃来自旧权限代次或登录代次的迟到回复。

### 重试的验收顺序

| 步骤 | 请求 | 预期 |
| --- | --- | --- |
| 1 | 操作 A 设置 `gender="自定义"`，提交后丢失回复 | 修改一次，版本只加 1 |
| 2 | 重连，操作 A 原样重试 | 返回当前资料，无第二次写入或通知 |
| 3 | 仍用 A，改成 `""` 或 `" 自定义 "` | 两种都冲突。即使 trim 后与原值相同，也属于不同原始补丁 |
| 4 | 操作 B 只修改昵称 | 性别保持为 `"自定义"` |
| 5 | 操作 C 清空性别，随后原样重试 A | 返回 C 之后的资料，性别仍为空，昵称沿用 B |
| 6 | 将来双层共存时分别从第 1、2 层重放 A | 相同原始字段得到相同摘要，结果与步骤 5 相同 |

## 5. 客户端和发送端的边界

| 层次 | 约定 |
| --- | --- |
| 共用客户端 | 资料中 `gender` 始终是字符串。修改接口用可空值，`None / null` 保留，`Some("") / ""` 清空。只提交用户实际修改的字段，防止旧快照覆盖其他设备刚提交的资料 |
| Android | 编辑器支持单行自由输入。Java/Kotlin 保留 null 和空串的区别，JNI 区分空指针与零长度 UTF-8 数组。建议用 `codePointCount` 检查长度并拒绝非法代理项。待重试操作连同原始补丁保存 |
| Windows 与 CLI | 桌面编辑和终端命令区分“没修改”和“清空”。按 Unicode 标量计数，终端按纯文本显示，避免把内容解释为命令或格式串 |
| 服务端 | 按[字段契约](RLFieldSince.md)做最终校验。未设置只存空串，显示占位文字留在本地。每个读取入口按权限构造可见资料，包括联系人、群成员和资料详情 |
| 网络发送 | 每条连接独占待发送对象。先确定可见字段，再按连接层一次性投影和编码。整帧在内存中完成大小校验后写出，写入或刷新失败可能已经发出部分字节，此时销毁连接。重连按操作 ID 恢复 |

## 6. 第一次升级与服务器开销

假设需要公开只读徽章。第 2 层将它添加在 `User.gender` 后，`updateProfile` 保持不变。第一版客户端持有的地址簿、资料和用户意图仍能用第一版契约表达。

```rust
fn queue_profile_reply(target, subject_id, request_id) -> Result<()> {
    authorize_read(target.viewer(), subject_id)?;
    target.enqueue_bounded(ProfileReply {
        session: target.session_generation(),
        viewer: target.viewer_id(),
        permission_generation: target.permission_generation(),
        subject_id,
        request_id,
    })
}

async fn write_profile_reply(connection, task) -> Result<()> {
    if !connection.matches(task.session, task.viewer) {
        return discard_stale_task();
    }
    let snapshot = load_current_profile(task.subject_id)?;
    let visible = authorize_and_project(snapshot, connection.viewer())?;
    let frame = make_profile_reply(task.request_id, visible);
    let bytes = generated_encode_frame(&frame, connection.layer())?;
    connection.write_if_still_authorized(task, bytes).await
}
```

队列只保留有界的任务和身份上下文，禁止排队裸字节后直接发送。上例展示读取资料的回复，业务请求仍只处理一次。写前用当前会话、权限代次与目标对象复核，代次变化时重新生成视图或拒绝。活跃连接的 RPC 无权时返回与请求号对应的权限错误，普通推送则丢弃。已失效会话的任务直接丢弃。若写入途中失去授权或超时，停止该连接，不在残帧后补写错误包。

同一份已提交的资料，给两台不同层的设备各做一次权限检查和序列化。第 1 层用 `fd531b53`，即使内存里有徽章也不写它。第 2 层用 `dd965b2e`，仅有徽章时掩码为 `0x02`。业务更新只执行一次。响应和推送共用发送规则，不能原地裁剪后复用上一个接收者的对象。

**成本来自哪里。** 设有 N 个接收者和 K 种布局。逐连接投递需要 N 次发送，每个对象只选一个布局，不必对每个接收者运行 K 次业务。第一版不加缓存。将来有性能数据后，可按事件版本、权限视图、层号和能力组合复用不可变的业务载荷。仅顶层 ID 相同不足以证明所有子对象相同。请求号、帧封装、TLS、背压和写前权限复核仍按连接处理。

**何时开放新层。** 先用生成器和固定向量验证两层收发，再给所有服务端实例开放 1–2，最后让第 2 层客户端接入。新增写操作如果在低层无法表达，客户端应提示升级，禁止截掉字段后报告成功。需要撤回第 2 层时先停止新层接入并处理已绑定连接，保留已提交资料。回退客户端能力不应删除业务数据。

## 7. 交付前验收

- [ ] 新服务只开 Layer 1 时，三端合法首包通过。0、2、重复初始化、非法首帧、未授权修改均拒绝。读到半帧时发送推送仍能继续原来的读取，网络超时按连接回收。
- [ ] 新建用户、单独改性别、更改其他字段、显式清空、全空格、前后空格、中文、emoji 都有确定结果。32 个标量值可提交，33 个拒绝。换行、控制字符、无效 UTF-8 不能入库。
- [ ] 测试位 3 清零却追加额外字节、置位却截断、未知位 4、尾随字节。校验失败时不修改任何字段。两端并发、提交后丢包和相同操作 ID 不同补丁按第 4 节验证。
- [ ] 未来单独跑双层用例。测试第 2 层无徽章、有徽章、两位都置位、第 1 层收到第 2 层 ID、基础 ID 误置 bit 1、嵌套类型变更和跨层重试。
- [ ] A 账号断网后切换 B 账号、切换服务、同账号重新认证、排队时撤销可见权限、另一端有迟到回复。不得串号，失效视图不得继续显示。撤权后不再发送被撤权对象的提示。
- [ ] 模型与协议编解码均来自 RL。把字段简写替换为等价的展开式后，生成结果和上述行为保持一致。

以上为设计阶段的验收清单。实际服务采用 Tokio 和 MySQL 8.4，见[协议](Protocol.md)、[存储](Database.md)和[发布记录](Deployment.md)。首发服务只接受 Layer 1。当前服务同时接受 Layer 1、2，以[私聊动态](Protocol.md#私聊动态)和[混合实测](../tools/check_actions.py)为准。
