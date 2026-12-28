"""Layer 3 golden vectors and full frame sizes. All messages are synthetic."""

from rl_codec import varint, read_varint


def reject(action):
    try:
        action()
    except ValueError:
        return
    raise AssertionError("Invalid RL input accepted")


def check_integers():
    def read(data, bits):
        position = 0

        def take(count):
            nonlocal position
            position += count
            if position > len(data):
                raise ValueError("Truncated field")
            return data[position - count:position]

        result = read_varint(take, bits)
        assert position == len(data)
        return result

    for bits in (32, 64):
        values = [0, 1, (1 << bits) - 1]
        values += [(1 << n) + delta for n in range(7, bits, 7) for delta in (-1, 0, 1)]
        for value in values:
            data = varint(value, bits)
            assert len(data) == max(1, (value.bit_length() + 6) // 7)
            assert read(data, bits) == value
            for end in range(len(data)):
                reject(lambda: read(data[:end], bits))
            extended = data[:-1] + bytes([data[-1] | 128, 0])
            reject(lambda: read(extended, bits))
        for last in range(1 << (bits % 7), 256):
            reject(lambda: read(b"\xff" * (bits // 7) + bytes([last]), bits))
        reject(lambda: varint(-1, bits))
        reject(lambda: varint(1 << bits, bits))


def history(count, sent, layer, group=False):
    messages = []
    for index in range(count):
        key = dict(conversation_id=42 if group else (42 << 32) | 7, message_id=index + 1)
        item = dict(key=key, sender_id=7 if index < sent else 42,
                    client_message_id=bytes.fromhex("000000000000400080000000000000") + bytes([index]),
                    created_at=index + 100, body=dict(text=dict(text="涟音测试")))
        if index < sent:
            item["author_summary"] = dict(recipients=1, delivered=1, read=1)
        else:
            item["my_receipt"] = dict(user_id=7, delivered_at=index + 101, read_at=index + 102)
            if layer < 3:
                item["my_receipt"]["key"] = key
        messages.append(item)
    return dict(request_id=1, response=dict(get_history=dict(messages=messages, page={})))


def frame_size(schema, sample, layer):
    data = schema.encode("Frame", sample, layer)
    frame = schema.decode("Frame", data, layer)
    assert schema.encode("Frame", frame, layer) == data
    return 4 + len(data)


def inbox(layer):
    messages = history(64, 32, layer)["response"]["get_history"]["messages"]
    rows = []
    for index, item in enumerate(messages):
        peer = 42 + index
        room = (peer << 32) | 7
        item["key"]["conversation_id"] = room
        if item["sender_id"] != 7:
            item["sender_id"] = peer
        rows.append(dict(conversation_id=room, type=1, user_id=peer, muted=bool(index % 2),
                         unread_count=index, last_message=item, last_visible_message_id=index + 1))
    return dict(request_id=1, response=dict(list_conversations=dict(conversations=rows, page={})))


def check_round_trips(schema):
    """Measure both directions independently, including both network length prefixes."""
    room = (42 << 32) | 7
    uid = bytes.fromhex("00000000000040008000000000000001")
    key = dict(conversation_id=room, message_id=1)

    def pagination(limit):
        return dict(snapshot_id=b"", page=dict(cursor=b"", limit=limit))

    def rpc(method, query, reply):
        return dict(request_id=1, request={method: query}), dict(request_id=1, response={method: reply})

    def measure(name, sample, expected):
        sizes = []
        for layer in (2, 3):
            sizes.append(tuple(frame_size(schema, f, layer) for f in sample(layer)))
        assert sizes == expected, (name, sizes)
        before, after = map(sum, sizes)
        print(f"{name}: {sizes[0]} -> {sizes[1]} B (request, response), "
              f"total {before} -> {after} B, saved {before - after} B ({(before - after) / before:.2%})")

    def hello(layer):
        query = dict(device=dict(device_id=uid, platform=1), client_version="0.1.0", supports_message_events=True)
        reply = dict(layer=layer, server_time=123, max_frame_bytes=1048576, heartbeat_interval_ms=30000,
                     supports_profiles=True, supports_group_profiles=True)
        return (dict(request_id=1, invoke_with_layer=dict(layer=layer, query=query)),
                dict(request_id=1, response=dict(hello=reply)))

    measure("Hello", hello, [(72, 56), (72, 48)])
    measure("Ping", lambda _: (dict(request_id=1, ping={}), dict(request_id=1, pong=dict(server_time=123))),
            [(24, 32), (24, 32)])
    measure("Updates", lambda _: rpc("get_updates", dict(after_seq=0, limit=64), {}), [(36, 44), (33, 44)])
    text = dict(conversation_id=room, client_message_id=uid, body=dict(text=dict(text="涟音测试")))
    measure("Text", lambda _: rpc("send_message", text, dict(key=key, created_at=100)), [(96, 56), (96, 56)])
    receipt = dict(key=key, user_id=7, delivered_at=101, read_at=102)
    read = dict(conversation_id=room, message_ids=[1])
    measure("Read", lambda _: rpc("report_read", read, dict(receipts=[receipt])), [(48, 80), (48, 80)])
    for count, sent, group, old, new in [(64, 0, False, 9524, 8244), (64, 32, False, 8500, 7572),
                                         (64, 64, False, 7476, 6900), (40, 2, True, 5908, 5130)]:
        query = dict(conversation_id=42 if group else room, pagination=pagination(count), include_media=True)
        request = dict(request_id=1, request=dict(get_history=query))
        measure(f"History ({sent} sent, {count - sent} received)",
                lambda layer: (request, history(count, sent, layer, group)), [(64, old), (61, new)])
        assert old - new == 9 * sent + 20 * (count - sent)
    conversations = dict(request_id=1, request=dict(list_conversations=dict(pagination=pagination(129))))
    measure("Inbox", lambda layer: (conversations, inbox(layer)), [(52, 12592), (50, 10960)])
    dialogs = [dict(conversation_id=((42 + i) << 32) | 7, revision=i + 1, draft="",
                    pinned=True, muted=False, archived=True, hidden_through=-1) for i in range(16)]
    measure("Dialogs", lambda _: rpc("sync_dialogs", dict(after_revision=0), dict(dialogs=dialogs)),
            [(36, 744), (36, 612)])
    chunk = dict(upload_id=uid, offset=65536, data=bytes(65536))
    measure("Upload", lambda _: rpc("upload_chunk", chunk, dict(next_offset=131072)), [(65592, 32), (65592, 32)])


def check_compact(schema):
    check_integers()
    assert schema.layer >= 3
    summary = dict(recipients=56, delivered=20, read=20)
    fixed = bytes.fromhex("b5c89219 38000000 14000000 14000000")
    compact = bytes.fromhex("4e96ad87 381414")
    for layer in [1, 2, 3]:
        data = schema.encode("ReceiptSummary", summary, layer)
        assert data == (fixed if layer < 3 else compact)
        assert vars(schema.decode("ReceiptSummary", data, layer)) == summary
    reject(lambda: schema.decode("ReceiptSummary", compact, 2))
    for bad in [b"", b"\x81\x00", b"\xff\xff\xff\xff\x10", b"\x01\x00"]:
        reject(lambda: schema.decode("ReceiptSummary", compact[:-1] + bad, 3))
    for bits in range(8):
        state = dict(pinned=bool(bits & 1), muted=bool(bits & 2), archived=bool(bits & 4), hidden_through=-1)
        data = schema.encode("DialogState", state, 3)
        assert data[:8] == bytes.fromhex("ff68ff57") + bits.to_bytes(4, "little")
        assert len(data) == len(schema.encode("DialogState", state, 2)) - 8
        assert schema.encode("DialogState", schema.decode("DialogState", data, 3), 3) == data
        reject(lambda: schema.decode("DialogState", data[:4] + b"\x08" + data[5:], 3))
    for value in [None, False, True]:
        data = schema.encode("DialogPatch", dict(muted=value), 3)
        assert schema.decode("DialogPatch", data, 3).muted is value
    for count in [0, 127, 128, 1 << 35, 1 << 63, (1 << 64) - 1]:
        dialog = dict(user_id=8, muted=True, unread_count=count, last_visible_message_id=123)
        data = schema.encode("Conversation", dialog, 3)
        assert data[4:8] == b"\x05\x00\x00\x00"
        decoded = schema.decode("Conversation", data, 3)
        assert decoded.muted and decoded.unread_count == count and decoded.last_visible_message_id == 123
    check_round_trips(schema)
