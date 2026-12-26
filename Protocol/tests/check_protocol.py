"""Run with Python 3.9+ and -B. Static checks for Ripple v1's flat proto3 subset."""

import re
import struct
import sys
from graphlib import TopologicalSorter
from pathlib import Path
from typing import NamedTuple


ROOT = Path(__file__).resolve().parents[1]
SCALARS = set("double float int32 int64 uint32 uint64 sint32 sint64 fixed32 fixed64 "
              "sfixed32 sfixed64 bool string bytes".split())


class Field(NamedTuple):
    number: int
    type: str
    oneof: str = ""
    label: str = ""


def check(condition, reason):
    if not condition:
        raise ValueError(reason)


def statements(path):
    text = path.read_text(encoding="utf-8")
    check(not text.startswith("\ufeff"), f"{path}: unexpected BOM")
    # Keep quoted strings intact when removing comments from the schema.
    text = re.sub(r'"(?:[^"\\]|\\.)*"|//[^\n]*|/\*.*?\*/',
                  lambda m: m[0] if m[0].startswith('"') else " ", text, flags=re.S)
    for statement in re.split(r"(?<=[{};])", text):
        if statement.strip():
            yield " ".join(statement.split())


def read_contracts():
    files = sorted((ROOT / "ripple/v1").glob("*.proto"))
    check(files, "No ripple/v1/*.proto files found")
    imports, owners, messages, enums = {}, {}, {}, {}
    enum_names = set()
    for path in files:
        source = path.relative_to(ROOT).as_posix()
        imports[source] = set()
        lines = list(statements(path))
        check(lines[:2] == ['syntax = "proto3";', "package ripple.v1;"],
              f"{source}: expected proto3 and package ripple.v1")
        current = oneof = ""
        for line in lines[2:]:
            where = f"{source} {current}: {line}"
            if line.startswith(("option ", "reserved ")):
                continue
            if line == "}":
                check(current, f"Unexpected closing brace in {where}")
                check(current not in enums or enums[current], f"Empty enum in {where}")
                if oneof:
                    oneof = ""
                else:
                    current = ""
            elif match := re.fullmatch(r'import "([^"]+)";', line):
                check(not current and match[1] not in imports[source], where)
                imports[source].add(match[1])
            elif match := re.fullmatch(r"(enum|message) (\w+) *\{", line):
                check(not current and match[2] not in owners, f"Invalid or duplicate type in {where}")
                current = match[2]
                owners[current] = source
                (enums if match[1] == "enum" else messages)[current] = {}
            elif match := re.fullmatch(r"oneof (\w+) *\{", line):
                check(current in messages and not oneof, where)
                oneof = match[1]
            elif current in enums:
                match = re.fullmatch(r"(\w+) *= *(-?\d+);", line)
                check(match, f"Invalid enum entry in {where}")
                name, number = match[1], int(match[2])
                values = enums[current]
                check(values or number == 0, f"First enum value must be zero in {where}")
                check(name not in enum_names and number not in values.values(), f"Duplicate enum in {where}")
                enum_names.add(name)
                values[name] = number
            else:
                match = re.fullmatch(r"(?:(optional|repeated) )?([\w.]+) (\w+) *= *(\d+)(?: *\[.*\])?;", line)
                check(current in messages and match, f"Unsupported declaration in {where}")
                label, kind, name, tag = match.groups()
                number = int(tag)
                check(0 < number < 2**29 and not 19000 <= number <= 19999, f"Invalid tag in {where}")
                check(not (oneof and label), f"Labeled oneof field in {where}")
                fields = messages[current]
                check(name not in fields and all(f.number != number for f in fields.values()),
                      f"Duplicate field name or tag in {where}")
                fields[name] = Field(number, kind, oneof, label or "")
        check(not current, f"{source}: unclosed {current}")

    for source, dependencies in imports.items():
        missing = dependencies - imports.keys()
        check(not missing, f"{source}: missing imports {sorted(missing)}")
    TopologicalSorter(imports).prepare()  # Refuse import cycles, including self-imports.
    check(not enum_names.intersection(owners), "Enum constant conflicts with a type name")
    for message, fields in messages.items():
        source = owners[message]
        for name, field in fields.items():
            if field.type not in SCALARS:
                check(owners.get(field.type) in imports[source] | {source},
                      f"{source} {message}.{name}: unknown type or missing import for {field.type}")
    return messages, enums


def check_frame(messages, enums):
    frame = messages["Frame"]
    expected = {"version": Field(1, "uint32"), "request_id": Field(2, "uint64"),
                "type": Field(3, "PacketType"), "method": Field(4, "Method")}
    for number, name in enumerate(("request", "response", "event", "ping", "pong"), 1):
        expected[name] = Field(number + 9, name.title(), "packet")
        check(enums["PacketType"]["PACKET_TYPE_" + name.upper()] == number, f"Unexpected packet type for {name}")
    check(frame == expected, "Frame header or packet fields changed")

    methods = {"METHOD_UNSPECIFIED": 0}
    requests, responses = messages["Request"], messages["Response"]
    check(responses["error"] == Field(1, "Error", "payload"), "Expected Response.error in payload at tag 1")
    check(requests and requests.keys() == responses.keys() - {"error"}, "Mismatched request/response names")
    for name, request in requests.items():
        response = responses[name]
        check(request.oneof == response.oneof == "payload" and request.number == response.number,
              f"{name}: mismatched request/response payload or tag")
        # Keep the registration payload type compatible with existing email clients.
        payload = "send_email_code" if name == "registration_code" else name
        operation = "".join(part.capitalize() for part in payload.split("_"))
        check(request.type == operation + "Request" and response.type == operation + "Response",
              f"{name}: check the RPC payload types {request.type} and {response.type}")
        methods["METHOD_" + name.upper()] = request.number
    check(enums["Method"] == methods, "Method names or numbers do not match RPC fields")

    # All keys and values in this particular Ping fit in a one-byte varint.
    ping = bytes([frame["version"].number << 3, 1, frame["request_id"].number << 3, 1,
                  frame["type"].number << 3, enums["PacketType"]["PACKET_TYPE_PING"],
                  frame["ping"].number << 3 | 2, 0])
    check(struct.pack(">I", len(ping)) + ping == bytes.fromhex("00000008 0801 1001 1804 6a00"),
          "Ping wire example changed")


def check_auth(messages):
    for key in ("Request", "Response"):
        check(not {11, 12}.intersection(field.number for field in messages[key].values()), "Retired RPC tags were reused")
    for tag, method in [(16, "register"),
                        (17, "password_login"), (18, "registration_code")]:
        check(messages["Request"][method].number == tag, f"Changed authentication tag for {method}")
    check(messages["RegisterRequest"] == {
        "operation_id": Field(1, "bytes"), "challenge_id": Field(2, "bytes"), "code": Field(3, "string"),
        "email": Field(4, "string"), "password": Field(5, "bytes"),
    }, "Registration challenge or credential fields changed")
    check(not messages["RegisterResponse"], "Registration must not issue a session")
    check(messages["PasswordLoginRequest"] == {"email": Field(1, "string"), "password": Field(2, "bytes")},
          "Password login must be independent of the registration challenge")
    check(messages["PasswordLoginResponse"] == {"session": Field(1, "Session")}, "Missing password session")


def check_messages(messages):
    check(messages["MessageKey"] == {"conversation_id": Field(1, "int64"), "message_id": Field(2, "int64")},
          "Messages must have a conversation-scoped ID")
    conversation = messages["Conversation"]
    check(conversation["conversation_id"].type == "int64"
          and conversation["user_id"] == Field(3, "int32", "peer")
          and conversation["group_id"] == Field(4, "int32", "peer"), "Conversation ID types changed")
    # Both participants must derive the same positive int64 outside the group ID range.
    for a, b in ((7, 42), (42, 7)):
        private_id = max(a, b) << 32 | min(a, b)
        check(private_id == 180388626439 and private_id > 0x7fffffff, "Private ID example changed")

    for name in ("SendMessageRequest", "ChatMessage"):
        check(messages[name]["client_message_id"].type == "bytes", f"{name}: expected binary client UUID")
    mention = messages["Mention"]
    check(mention["offset"] == Field(2, "uint32") and mention["length"] == Field(3, "uint32"),
          "Mention byte range fields changed")
    text = "👋 @小明".encode("utf-8")
    offset, length = 5, 7
    check(text[offset:offset + length].decode("utf-8") == "@小明", "UTF-8 mention example changed")

    # A client may report messages 1 and 3 without marking message 2 as seen.
    for name in ("ReportReadRequest", "ReportDeliveredRequest"):
        check(messages[name]["conversation_id"] == Field(1, "int64")
              and messages[name]["message_ids"] == Field(2, "int64", label="repeated"),
              f"{name}: expected explicit per-conversation message IDs")
    for name in ("Receipt", "ListReadersRequest", "ChatMessage"):
        check(messages[name]["key"].type == "MessageKey", f"{name}: expected a per-message key")
    check(messages["SyncEvent"]["sync_seq"] == Field(1, "int64"), "Sync sequence field changed")


def check_chat_capabilities(messages, enums):
    # Keep the opt-in tags stable. An omitted flag must retain its proto3 false default.
    check(messages["HelloRequest"]["supports_message_events"] == Field(4, "bool"),
          "Client message-event capability changed")
    check(messages["HelloResponse"]["supports_message_events"] == Field(5, "bool")
          and messages["HelloResponse"]["supports_profiles"] == Field(6, "bool"),
          "Server capability fields changed")
    check(messages["HelloResponse"]["supports_group_profiles"] == Field(7, "bool"),
          "Group profile negotiation changed")
    check(messages["Group"]["description"] == Field(8, "string")
          and messages["CreateGroupRequest"]["description"] == Field(5, "string")
          and messages["CreateGroupRequest"]["avatar_jpeg"] == Field(6, "bytes")
          and messages["GetGroupRequest"]["include_avatar"] == Field(2, "bool")
          and messages["GetGroupResponse"]["avatar_jpeg"] == Field(3, "bytes")
          and "avatar_jpeg" not in messages["Group"], "Group lists must not carry full JPEGs")
    clear = messages["ClearPrivateHistoryRequest"]
    check(clear["operation_id"] == Field(1, "bytes")
          and clear["conversation_id"] == Field(2, "int64")
          and clear["through_message_id"] == Field(3, "int64")
          and messages["ClearPrivateHistoryResponse"]["through_message_id"] == Field(2, "int64"),
          "Private history clear must explicitly specify and acknowledge a cutoff")
    deletion = messages["DeleteMessagesRequest"]
    check(deletion["operation_id"] == Field(1, "bytes")
          and deletion["conversation_id"] == Field(2, "int64")
          and deletion["message_ids"] == Field(3, "int64", label="repeated")
          and deletion["for_everyone"] == Field(4, "bool"), "Deletion scope or identity changed")
    for tag, name, kind in [(10, "message", "ChatMessage"), (11, "receipt", "ReceiptChanged"),
                            (12, "deleted", "MessagesDeleted"), (17, "suppressed", "Suppressed")]:
        check(messages["SyncEvent"][name] == Field(tag, kind, "update"),
              f"Invalid SyncEvent projection for {name}")
    check(messages["ChatMessage"]["my_receipt"] == Field(6, "Receipt")
          and messages["ChatMessage"]["author_summary"] == Field(7, "ReceiptSummary"),
          "Viewer-specific message receipts changed")
    check(messages["Receipt"]["delivered_at"] == Field(3, "int64", label="optional")
          and messages["Receipt"]["read_at"] == Field(4, "int64", label="optional"),
          "Receipt timestamps must preserve absence")

    # Omitted profile updates preserve the old field. An explicit empty avatar ID removes it.
    check(messages["User"]["avatar_file_id"] == Field(3, "bytes")
          and messages["User"]["revision"] == Field(4, "int64")
          and messages["User"]["avatar"] == Field(5, "FileInfo"), "Avatar reference or metadata changed")
    check(messages["UpdateProfileRequest"]["nickname"] == Field(2, "string", label="optional")
          and messages["UpdateProfileRequest"]["avatar_file_id"] == Field(3, "bytes", label="optional"),
          "Profile updates must preserve omitted fields")
    check(enums["FilePurpose"]["FILE_PURPOSE_USER_AVATAR"] == 2
          and messages["DownloadChunkRequest"]["user_id"] == Field(5, "int32", "source"),
          "Avatar upload purpose or download source changed")


def check_rust_dispatch(messages):
    # prost maps each snake_case payload tag to an enum variant.
    source = (ROOT / "rust/src/envelope.rs").read_text(encoding="utf-8")
    pairs = re.search(r"rpc_pairs!\s*\{([^}]*)\}", source)
    check(pairs, "Could not locate the Rust RPC dispatch table")
    variants = [v.strip() for v in pairs[1].split(",") if v.strip()]
    expected = {"".join(part.capitalize() for part in name.split("_")) for name in messages["Request"]}
    check(len(variants) == len(set(variants)), "Duplicate Rust RPC variant")
    check(set(variants) == expected, f"Rust RPC drift: {sorted(set(variants) ^ expected)}")


if __name__ == "__main__":
    try:
        messages, enums = read_contracts()
        check_messages(messages)
        check_chat_capabilities(messages, enums)
        check_frame(messages, enums)
        check_auth(messages)
        check_rust_dispatch(messages)
        print(f"Checked {len(messages)} messages, {len(enums)} enums and {len(messages['Request'])} RPC pairs.")
    except KeyError as error:
        sys.exit(f"Protocol check failed: missing {error}")
    except (ValueError, OSError) as error:
        sys.exit(f"Protocol check failed: {error}")
