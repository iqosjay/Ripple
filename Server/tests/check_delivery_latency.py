"""Compare two local private send paths using synthetic sealed envelopes and real loopback TLS.

Run with --mysql-bin .local/mysql-8.4.13-winx64/bin --binaries target/release.
Each sample starts just before a Python send_message RPC. The RPC latency is
measured at the decoded response. Commit observation is an upper bound from a
separate MySQL reader, sampled about every 2 ms. Receipt is measured after the
peer decodes GetUpdates, not at the coalescible InboxChanged hint. This excludes
the interactive clients, encryption, WAN, and rendering.
"""
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor
from functools import partial
from math import ceil
import os
from pathlib import Path
import secrets
import shutil
import socket
import subprocess
import sys
import tempfile
from time import perf_counter, sleep
import uuid

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "tools"))
from check_calls import arguments, temporary_database
from check_email import fixture_database, register, run, take_notice
from sealed_fixture import envelope, publish


def operation():
    return uuid.uuid4().bytes


def observe(reader, room, start, end):
    # One SELECT observes a single committed snapshot. No server wall clock
    # participates in the latency calculations.
    statement = (
        f"SELECT (SELECT last_message_id FROM ripple_conversations WHERE conversation_id={room}),"
        "pending_count,pending_bytes,COALESCE((SELECT CAST(UNIX_TIMESTAMP(CURRENT_TIMESTAMP(3))*1000 "
        "- MIN(accepted_ms) AS SIGNED) FROM ripple_send_queue WHERE failure IS NULL),0) "
        "FROM ripple_send_capacity WHERE slot=1;\n"
    ).encode("ascii")
    seen, samples = [], []
    deadline = perf_counter() + 30
    while perf_counter() < deadline:
        reader.stdin.write(statement)
        reader.stdin.flush()
        line = reader.stdout.readline()
        t = perf_counter()
        last, jobs, size, age = [int(s) if s != b"NULL" else 0 for s in line.split()]
        assert start + len(seen) <= last <= end
        seen.extend([t] * (last - start - len(seen)))
        samples.append((jobs, size, max(0, age)))
        if last == end:
            assert jobs == size == 0
            return seen, samples
        sleep(0.002)
    raise AssertionError("Timed out observing private commits")


def receive(peer, uid, room, offset, operations):
    delivered = []
    hints = 0
    while len(delivered) < len(operations):
        take_notice(peer, "inbox_changed")
        hints += 1
        while True:
            page = peer.call("get_updates", after_seq=offset + len(delivered), limit=64)
            t = perf_counter()
            for event in page.events:
                row = event.message
                assert row.sender_id == uid and row.key.conversation_id == room
                assert row.client_message_id == operations[len(delivered)]
                assert row.key.message_id == event.sync_seq == offset + len(delivered) + 1
                delivered.append(t)
            assert page.through_seq == offset + len(delivered)
            if not page.has_more:
                break
    return delivered, hints


def burst(sender, peer, reader, uid, room, offset, body, queued, count):
    operations = [operation() for _ in range(count)]
    requests = [dict(conversation_id=room, client_message_id=op, allow_pending=queued,
                     body={"sealed": dict(body, ciphertext=secrets.token_bytes(128))}) for op in operations]
    starts, replies = [], []
    with ThreadPoolExecutor(2) as pool:
        receiving = pool.submit(receive, peer, uid, room, offset, operations)
        observing = pool.submit(observe, reader, room, offset, offset + count)
        for request in requests:
            starts.append(perf_counter())
            result = sender.call("send_message", **request)
            replies.append(perf_counter())
            assert result.client_message_id == request["client_message_id"]
            assert result.state == (1 if queued else 2)
        delivered, hints = receiving.result(timeout=30)
        committed, samples = observing.result(timeout=30)
    assert len(delivered) == len(committed) == len(replies)
    assert hints > 0
    for index in (0, count - 1):
        result = sender.call("get_send_status", conversation_id=room, client_message_id=operations[index]).result
        assert result.state == 2 and result.key.message_id == offset + index + 1
    elapsed = max(delivered[-1], replies[-1]) - starts[0]
    latencies = [[(t - start) * 1000 for start, t in zip(starts, times)]
                 for times in (replies, committed, delivered)]
    return latencies, samples, hints, elapsed


def report(mode, blocks):
    count = sum(len(block[0][0]) for block in blocks)
    elapsed = sum(block[3] for block in blocks)
    hints = sum(block[2] for block in blocks)
    samples = [sample for block in blocks for sample in block[1]]
    jobs, size, age = map(max, zip(*samples))
    print(f"{mode}: n={count}, {count / elapsed:.1f} msg/s, consumed hints={hints}, "
          f"sampled peaks jobs={jobs} bytes={size} oldest_ms={age}, samples={len(samples)}")
    for i, label in enumerate(("RPC reply", "commit observed", "peer GetUpdates decoded")):
        values = sorted(t for block in blocks for t in block[0][i])
        quantiles = [values[ceil(count * p / 100) - 1] for p in (50, 95, 99)]
        assert quantiles[0] > 0
        print(f"  {label} p50/p95/p99 ms: " + "/".join(f"{q:.2f}" for q in quantiles))


def suite(server, connect, listener, *, reader, **_):
    with server() as port, connect(port) as first, connect(port) as peer:
        uid, _, _ = register(first, listener)
        member, _, _ = register(peer, listener)
        room = (max(uid, member) << 32) | min(uid, member)
        contact = first.call("request_contact", target_id=member, operation_id=operation()).contact
        peer.call("decide_contact", application_id=contact.application_id, accept=True, operation_id=operation())
        publish(first)
        publish(peer)
        body = envelope(first, member)
        peer.call("list_contacts", watch_changes=True)
        offset = 0
        results = defaultdict(list)
        # Warm both paths and balance their position in the run (ABBA).
        for count, sequence in ((5, [False, True]), (50, [False, True, True, False])):
            for queued in sequence:
                block = burst(first, peer, reader, uid, room, offset, body, queued, count)
                if count == 50:
                    results["queued ACCEPTED" if queued else "synchronous SENT"].append(block)
                offset += count
        for mode, blocks in results.items():
            report(mode, blocks)


def main():
    mysql_bin, binaries = arguments(__doc__)
    for key in ("RIPPLE_MYSQL_URL", "RIPPLE_TURN_SECRET_FILE", "RIPPLE_TURN_URLS"):
        os.environ.pop(key, None)
    with tempfile.TemporaryDirectory(prefix="ripple-latency-") as temp, socket.socket() as listener:
        folder = Path(temp)
        for name in ("ripple-server.exe", "rlc.exe"):
            shutil.copyfile(binaries / name, folder / name)
        listener.bind(("127.0.0.1", 0))
        listener.listen()
        listener.settimeout(15)
        with temporary_database(mysql_bin, folder) as url:
            args, env = fixture_database(mysql_bin, url)
            with subprocess.Popen(args, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=subprocess.DEVNULL) as reader:
                run(folder, folder, url, listener, False, suite=partial(suite, reader=reader), mysql_bin=mysql_bin)


if __name__ == "__main__":
    main()
