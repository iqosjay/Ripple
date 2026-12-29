"""Verify CLI text drafts against Android-platform RPCs on a disposable local Windows server."""

import os
import re
import subprocess
import time
import uuid

from check_calls import main
from check_email import register, take_notice


def operation():
    return uuid.uuid4().bytes


def snapshot(client):
    result = client.call("sync_dialogs")
    assert not result.more and not result.conflict
    return {row.conversation_id: row for row in result.dialogs}


def patch(client, room, text, **flags):
    current = snapshot(client).get(room)
    revision = current.revision if current else 0
    reply = client.call("sync_dialogs", patch=dict(
        conversation_id=room, expected_revision=revision, draft=text, **flags))
    assert not reply.conflict and len(reply.dialogs) == 1
    row = reply.dialogs[0]
    assert row.conversation_id == room and row.revision > revision and row.draft == text
    return row


def flags(row):
    return row.pinned, row.muted, row.archived, row.hidden_through


def history(client, room):
    messages = client.call("get_history", conversation_id=room).messages
    return [item.body.text.text for item in sorted(messages, key=lambda item: item.key.message_id)]


def suite(server, connect, listener, *, binaries, folder, tls):
    executable = binaries / "ripple-cli.exe"
    if not executable.is_file():
        raise RuntimeError("Build ripple-cli in the same folder as ripple-server first")
    with server() as port, connect(port) as phone, connect(port) as peer:
        owner, email, password = register(phone, listener)
        member, _, _ = register(peer, listener)
        pending = phone.call("request_contact", target_id=member, operation_id=operation()).contact
        peer.call("decide_contact", application_id=pending.application_id, accept=True, operation_id=operation())
        private = (max(owner, member) << 32) | min(owner, member)
        group = phone.call("create_group", name="Loopback", join_policy="JOIN_POLICY_OPEN",
                           operation_id=operation()).group.group_id
        peer.call("join_group", group_id=group, operation_id=operation())

        chat = f"/chat {member}"
        room = f"/group {group}"
        direct_text = "  来自手机 🌊\n第二行  "
        group_text = "群聊 · Android"
        private_row = patch(phone, private, direct_text, pinned=True, muted=True)
        group_row = patch(phone, group, group_text, archived=True, muted=True)
        other_text = "another account's unsent content"
        patch(peer, private, other_text)
        patch(peer, group, other_text)
        peer_original = snapshot(peer)
        assert not history(peer, private) and not history(peer, group)

        def cli(commands, expected, *, login=False, concurrent=None, expect_notice=False):
            request = ("\n".join([*commands, "q"]) + "\n").encode()
            if login:
                request = b"\n" + email + b"\n" + password + b"\n" + request
            args = [executable, "login", "--server", f"127.0.0.1:{port}", "--ca", tls / "ca.pem"]
            env = dict(os.environ, LOCALAPPDATA=str(folder / "cli"))
            # Capture the entire terminal stream. Never print account details or credentials.
            with subprocess.Popen(args, cwd=folder, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.PIPE, creationflags=subprocess.CREATE_NO_WINDOW
                                  | subprocess.BELOW_NORMAL_PRIORITY_CLASS) as process:
                try:
                    if concurrent:
                        old, new = concurrent
                        process.stdin.write(f"{chat}\n/draft {old}\n".encode())
                        process.stdin.flush()
                        # Wait for the CLI's write to commit before replacing it from Android.
                        deadline = time.monotonic() + 12
                        while snapshot(phone)[private].draft != old:
                            if process.poll() is not None or time.monotonic() >= deadline:
                                raise AssertionError("Missing intermediate CLI draft")
                            time.sleep(0.05)
                        patch(phone, private, new)
                    output, errors = process.communicate(input=request, timeout=25)
                finally:
                    if process.poll() is None:
                        process.kill()
                        process.wait(timeout=5)
            assert process.returncode == 0, "Local CLI failed"
            assert password not in output + errors and other_text.encode() not in output + errors
            assert (b"Signed in." if login else b"Session restored.") in output
            actual = re.findall(r"  Draft #(\d+)  ([^\r\n]*)", output.decode("utf-8"))
            wanted = [(str(key), text.replace("\n", "↵")) for key, text in expected]
            assert actual == wanted, "Unexpected draft output"
            if expect_notice:
                assert not vars(take_notice(phone, "inbox_changed"))
            rows = snapshot(phone)
            assert flags(rows[private]) == flags(private_row) and flags(rows[group]) == flags(group_row)
            assert snapshot(peer) == peer_original, "Changed another account's private state"
            return rows

        cli([chat, "/draft", "/back", room, "/draft"],
            [(member, direct_text), (group, group_text)], login=True)
        assert snapshot(phone) == {private: private_row, group: group_row}
        phone.call("list_contacts", watch_changes=True)
        peer.call("list_contacts", watch_changes=True)
        previous_notices = sum(event.has("inbox_changed") for event in peer.pushes)
        direct_edit = "  CLI 私聊 📎  "
        group_edit = "CLI 群聊 ✨"
        rows = cli([chat, f"/draft {direct_edit}", "/back", room, f"/draft {group_edit}"],
                   [(member, direct_edit), (group, group_edit)], expect_notice=True)
        phone.call("list_contacts", watch_changes=False)
        peer.call("list_contacts", watch_changes=False)
        assert sum(event.has("inbox_changed") for event in peer.pushes) == previous_notices, (
            "Draft notices must stay on the owner's account")
        assert rows[private].draft == direct_edit and rows[group].draft == group_edit
        assert rows[private].revision > private_row.revision and rows[group].revision > group_row.revision
        assert not history(peer, private) and not history(peer, group)
        print("Android and CLI restored and updated private and group drafts with dialog flags intact.")

        rows = cli([chat, "/clear-draft", "/back", room, "/clear-draft"], [(member, ""), (group, "")])
        assert not rows[private].draft and not rows[group].draft
        patch(phone, private, direct_text)
        patch(phone, group, group_text)
        rows = cli([chat, "/send separate", "/draft", "/send", "/draft", "/back",
                    room, "/draft", "/send", "/draft"],
                   [(member, direct_text), (member, ""), (group, group_text), (group, "")])
        assert not rows[private].draft and not rows[group].draft
        assert history(peer, private) == ["separate", direct_text]
        assert history(peer, group) == [group_text]
        print("Clear and send passed. Only submitted text became visible to the other account.")

        old, new = "CLI original", "手机上的新草稿"
        rows = cli(["/send", "/draft"], [(member, old), (member, new)], concurrent=(old, new))
        assert rows[private].draft == new and history(peer, private)[-1] == old
        print("Sending an older CLI draft preserved the concurrent Android edit.")


if __name__ == "__main__":
    main(suite, __doc__)
