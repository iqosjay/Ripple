"""Check business contracts and independent RL vectors with a previously built rlc."""

import argparse
import zlib
from pathlib import Path
from rl_codec import bindings
from check_compact import check_compact


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binaries", type=Path, default=Path(__file__).resolve().parents[2] / "target/debug")
    if not __debug__:
        parser.error("Run without -O")
    check_schema(bindings(parser.parse_args().binaries))


def check_schema(schema):
    def fields(name):
        return {m["name"]: ("[" + m["type"] + "]" if m["list"] else m["type"]) +
                ("?" if m["optional"] else "") for m in schema.types[name]["members"]}

    def choices(name):
        return {m["name"]: (m["tag"], m["type"]) for m in schema.types[name]["members"]}

    def check(name, **expected):
        actual = fields(name)
        for key, ty in expected.items():
            assert actual.get(key) == ty, (name, key, actual, ty)

    requests = choices("Request")
    responses = choices("Response")
    for layout in schema.constructors:
        assert zlib.crc32(layout["signature"].encode()) == layout["id"]
    assert responses.pop("error")[1] == "Error"
    assert requests.keys() == responses.keys()
    assert len(set(schema.methods.values())) == len(requests) == 52
    assert fields("SetChatActionRequest") == dict(peer_id="i32", action="ChatAction")
    assert not fields("SetChatActionResponse")
    assert fields("RlEventChatAction") == dict(peer_id="i32", action="ChatAction", ttl_ms="u32")
    assert fields("DeviceKey") == dict(user_id="i32", public_key="bytes")
    assert fields("PublishDeviceKeyRequest") == dict(public_key="bytes")
    assert not fields("PublishDeviceKeyResponse")
    check("GetDeviceKeysRequest", peer_id="i32")
    check("GetDeviceKeysResponse", devices="[DeviceKey]")
    check("SealedMessage", sender_key="bytes", keys="[SealedKey]", ciphertext="bytes", file_id="bytes")
    check("SealedKey", public_key="bytes", encapsulated="bytes", wrapped_key="bytes")
    assert choices("MessageBodyContent")["sealed"][1] == "SealedMessage"
    for method, (tag, request) in requests.items():
        assert schema.methods[method] == schema.types[request]["layouts"][-1]["id"] == tag
        assert request.endswith("Request") and responses[method][1] == request[:-7] + "Response"
    assert fields("RegisterRequest") == dict(operation_id="bytes", challenge_id="bytes", code="string",
                                             email="string", password="bytes")
    assert not fields("RegisterResponse")
    assert fields("PasswordResetCodeRequest") == fields("RegistrationCodeRequest")
    assert fields("PasswordResetCodeResponse") == fields("RegistrationCodeResponse")
    assert fields("ResetPasswordRequest") == fields("RegisterRequest")
    assert not fields("ResetPasswordResponse")
    assert fields("PasswordLoginRequest") == dict(email="string", password="bytes")
    assert fields("PasswordLoginResponse") == dict(session="Session?")
    assert "email" not in fields("User")
    check("Account", profile="User?", email="string")
    check("User", avatar_file_id="bytes", revision="i64", avatar="FileInfo?", bio="string", gender="string")
    check("UpdateProfileRequest", nickname="string?", avatar_file_id="bytes?", bio="string?", gender="string?")
    check("ProfileChanged", user_id="i32", revision="i64")
    assert not fields("ProfileAccessChanged")
    assert schema.enums["FilePurpose"]["FILE_PURPOSE_USER_AVATAR"] == 2
    assert choices("DownloadChunkRequestSource")["user_id"][1] == "i32"
    assert fields("MessageKey") == dict(conversation_id="i64", message_id="i64")
    check("Conversation", conversation_id="i64", peer="ConversationPeer?")
    assert {n: t for n, (_, t) in choices("ConversationPeer").items()} == dict(user_id="i32", group_id="i32")
    for a, b in ((7, 42), (42, 7)):
        assert (max(a, b) << 32 | min(a, b)) == 180388626439
    check("SendMessageRequest", client_message_id="bytes")
    check("ChatMessage", client_message_id="bytes", key="MessageKey?", my_receipt="Receipt?",
          author_summary="ReceiptSummary?")
    check("Mention", offset="u32", length="u32")
    assert "👋 @小明".encode("utf-8")[5:12].decode("utf-8") == "@小明"
    for name in ("ReportDeliveredRequest", "ReportReadRequest"):
        check(name, conversation_id="i64", message_ids="[i64]")
    check("Receipt", key="MessageKey?", delivered_at="i64?", read_at="i64?")
    check("ListReadersRequest", key="MessageKey?")
    check("SyncEvent", sync_seq="i64", update="SyncEventUpdate?")
    for name, ty in (("message", "ChatMessage"), ("receipt", "ReceiptChanged"),
                     ("deleted", "MessagesDeleted"), ("suppressed", "Suppressed")):
        assert choices("SyncEventUpdate")[name][1] == ty
    check("HelloRequest", device="Device?", supports_message_events="bool")
    assert fields("Device") == dict(device_id="bytes", platform="Platform")
    device_id = bytes.fromhex("000102030405460788090a0b0c0d0e0f")
    # The Layer 1 Device constructor and UUID bytes are identical across platforms.
    prefix = bytes.fromhex("c30085ed 10") + device_id + bytes(3)
    platforms = ("ANDROID", "WINDOWS_CLI", "WINDOWS_DESKTOP", "LINUX_CLI", "LINUX_DESKTOP", "WEB")
    for number, name in enumerate(platforms, start=1):
        device = dict(device_id=device_id, platform="PLATFORM_" + name)
        encoded = schema.encode("Device", device, 1)
        assert encoded == prefix + number.to_bytes(4, "little")
        assert vars(schema.decode("Device", encoded, 1)) == dict(device_id=device_id, platform=number)
    check("HelloResponse", supports_message_events="bool", supports_profiles="bool", supports_group_profiles="bool")
    check("Group", description="string")
    assert "avatar_jpeg" not in fields("Group")
    check("CreateGroupRequest", description="string", avatar_jpeg="bytes")
    check("GetGroupRequest", include_avatar="bool")
    check("GetGroupResponse", avatar_jpeg="bytes")
    check("ClearPrivateHistoryRequest", operation_id="bytes", conversation_id="i64", through_message_id="i64")
    check("ClearPrivateHistoryResponse", through_message_id="i64")
    check("DeleteMessagesRequest", operation_id="bytes", conversation_id="i64",
          message_ids="[i64]", for_everyone="bool")
    ping = schema.encode("Frame", dict(request_id=1, ping={}))
    assert ping == bytes.fromhex("6075c699 0100000000000000 875c7e30 0570e3e4")
    assert schema.encode("Frame", schema.decode("Frame", ping)) == ping
    for layer in range(1, schema.layer + 1):
        for name in requests:
            for kind in ("request", "response"):
                frame = dict(request_id=7, **{kind: {name: {}}})
                if layer == 1 and name == "set_chat_action":
                    try:
                        schema.encode("Frame", frame, layer)
                    except ValueError:
                        continue
                    raise AssertionError("Layer 2 action leaked to Layer 1")
                encoded = schema.encode("Frame", frame, layer)
                parsed = schema.decode("Frame", encoded, layer)
                assert getattr(parsed, kind).has(name)
                assert schema.encode("Frame", parsed, layer) == encoded
    check_compact(schema)
    print(f"Verified {len(requests)} RL RPC pairs across {schema.layer} layers, business contracts and Ping.")


if __name__ == "__main__":
    main()
