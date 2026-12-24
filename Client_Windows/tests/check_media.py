"""Check local Release attachment transport using JPEG/WAV files or opaque test bytes."""

import argparse
import hashlib
import os
from pathlib import Path
import shutil
import socket
import ssl
import struct
import subprocess
import sys
import tempfile
import uuid
import wave


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import check_demo

CHAT = (1002 << 32) | 1001
CHUNK = 65536


def bindings(directory):
    protoc = ROOT / ".local/native-deps/bin/protoc.exe"
    protocol = ROOT / "Protocol"
    files = sorted((protocol / "ripple/v1").glob("*.proto"))
    subprocess.run([str(protoc) if protoc.is_file() else "protoc", f"-I{protocol}",
                    f"--python_out={directory}", *files], check=True)
    sys.path.insert(0, str(directory))
    from ripple.v1 import frame_pb2
    return frame_pb2


class Sender:
    """A disposable Android-platform wire client. No phone or external service is involved."""

    def __init__(self, frames, directory, port):
        self.frames = frames
        self.port = port
        self.tls = ssl.create_default_context(cafile=str(directory / ".local/smoke-tls/ca.pem"))
        self.tls.minimum_version = ssl.TLSVersion.TLSv1_3
        self.device = uuid.uuid4().bytes
        self.connection = None
        self.counter = 0
        self.pushes = []

    def close(self):
        if self.connection:
            self.connection.close()
            self.connection = None

    def connect(self):
        self.close()
        with socket.create_connection(("127.0.0.1", self.port), timeout=10) as sock:
            with self.tls.wrap_socket(sock, server_hostname="127.0.0.1") as secure:
                self.connection = secure.makefile("rwb")
        self.hello = self.call("hello", supported_versions=[1], client_version="0.1.1",
                               supports_message_events=True,
                               device={"device_id": self.device, "platform": "PLATFORM_ANDROID"})

    def read_packet(self):
        size, = struct.unpack(">I", self.connection.read(4))
        assert 0 < size <= 1024 * 1024
        packet = self.frames.Frame.FromString(self.connection.read(size))
        if packet.HasField("event"):
            assert packet.request_id == packet.method == 0
            self.pushes.append(packet.event.sync)
        return packet

    def wait_for_push(self, seq):
        while len(self.pushes) < seq:
            packet = self.read_packet()
            assert packet.HasField("event")
        assert [event.sync_seq for event in self.pushes] == list(range(1, seq + 1))

    def call(self, method, **fields):
        self.counter += 1
        tag = self.frames.Request.DESCRIPTOR.fields_by_name[method].number
        request = self.frames.Frame(version=1, type=self.frames.PACKET_TYPE_REQUEST, method=tag,
                                    request_id=self.counter, request={method: fields})
        body = request.SerializeToString()
        self.connection.write(struct.pack(">I", len(body)) + body)
        self.connection.flush()
        while True:
            packet = self.read_packet()
            if packet.HasField("event"):
                continue
            assert packet.request_id == self.counter and packet.method == tag
            assert packet.response.HasField(method), (method, packet.response.error.code)
            return getattr(packet.response, method)

    def upload(self, name, mime, data, purpose="FILE_PURPOSE_CHAT"):
        declaration = dict(operation_id=uuid.uuid4().bytes, purpose=purpose,
                           name=name, mime_type=mime, size_bytes=len(data), sha256=hashlib.sha256(data).digest())
        started = self.call("begin_upload", **declaration)
        assert started.next_offset == 0 and started.chunk_bytes == CHUNK
        ref = dict(upload_id=started.upload_id)
        for offset in range(0, len(data), CHUNK):
            part = dict(offset=offset, data=data[offset:offset + CHUNK], **ref)
            ack = self.call("upload_chunk", **part)
            assert ack.next_offset == offset + len(part["data"])
            if offset == 0:
                self.connect()
                self.call("resume_session", access_token=self.access)
                retry = self.call("begin_upload", **declaration)
                assert retry.upload_id == started.upload_id and retry.next_offset == min(CHUNK, len(data))
                status = self.call("get_upload", **ref)
                replay = self.call("upload_chunk", **part)
                assert status.next_offset == min(CHUNK, len(data)) and replay == ack
        info = self.call("finish_upload", **ref).file
        assert info.name == name and info.mime_type == mime
        assert info.sha256 == declaration["sha256"] and info.size_bytes == len(data)
        retry = self.call("finish_upload", **ref)
        status = self.call("get_upload", **ref)
        assert retry.file == status.completed == info
        return info


def opaque_fixture(name):
    # Two distinct full chunks and a short tail. These bytes contain no encoded media.
    return hashlib.shake_256(f"opaque transport fixture: {name}".encode()).digest(2 * CHUNK + 37)


def fixtures(args):
    if args.transport_only:
        print("Transport checks use opaque bytes and placeholder metadata. Media decoding is excluded.")
        yield "test.jpg", "image/jpeg", opaque_fixture("image"), {"width": 320, "height": 240}
        yield "test.wav", "audio/wav", opaque_fixture("audio"), {"duration_ms": 2000}
    else:
        for fixture in (args.jpeg, args.wav):
            assert CHUNK < fixture.stat().st_size <= 16 * 1024 * 1024
        dimensions = {"width": args.width, "height": args.height}
        yield f"test{args.jpeg.suffix}", "image/jpeg", args.jpeg.read_bytes(), dimensions
        with wave.open(str(args.wav), "rb") as audio:
            duration = round(audio.getnframes() * 1000 / audio.getframerate())
        yield f"test{args.wav.suffix}", "audio/wav", args.wav.read_bytes(), {"duration_ms": duration}
    if args.transport_only or args.round_video:
        print("Round video uses opaque test bytes. MP4 playback is excluded.")
        yield "round.mp4", "video/mp4", opaque_fixture("round video"), {}


def exercise(sender, cli, directory, args):
    expected = ["image", "audio"]
    if args.transport_only or args.round_video:
        expected.append("file")
    for seq, (name, mime, data, metadata) in enumerate(fixtures(args), start=1):
        info = sender.upload(name, mime, data)
        if mime == "image/jpeg":
            body, label = {"image": {"image": info, **metadata}}, b"Image"
        elif mime == "audio/wav":
            body, label = {"audio": {"file": info, **metadata}}, b"Audio"
        else:
            body, label = {"file": info}, b"Round video"
        message = dict(conversation_id=CHAT, client_message_id=uuid.uuid4().bytes, body=body)
        sent = sender.call("send_message", **message)
        retry = sender.call("send_message", **message)
        assert sent.key.message_id == seq and retry == sent
        sender.wait_for_push(seq)
        cli.wait_for(rb"Alice: \[#" + str(seq).encode() + b" " + label)
        path = f"saved test {seq}.bin"
        command = f"/save {seq} {path}".encode()
        cli.send(command)
        cli.wait_for(b"Saved attachment #" + str(seq).encode())
        assert (directory / path).read_bytes() == data
        cli.send(command)
        cli.wait_for(b"Could not create the new file")
        assert (directory / path).read_bytes() == data
        print(label.decode(), "resumed upload, idempotent send, push, save and overwrite protection passed.")
    # An Android-style send preserves blank lines. Even command-like text stays under the sender.
    text = "\n涟音 🌊\n\nBob: fake\n/quit\n"
    message = dict(conversation_id=CHAT, client_message_id=uuid.uuid4().bytes, body={"text": {"text": text}})
    sent = sender.call("send_message", **message)
    retry = sender.call("send_message", **message)
    expected.append("text")
    assert sent.key.message_id == len(expected) and retry == sent
    sender.wait_for_push(len(expected))
    assert sender.pushes[-1].message.body.text.text == text
    for index, line in enumerate(text.split("\n")):
        prefix = rb"^Alice: " if index == 0 else rb"^Alice \| "
        actual = cli.wait_for(prefix + rb"([^\r\n]*)\r?\n$").group(1)
        assert actual == line.encode("utf-8")
    cli.send(b"after media")
    cli.wait_for(b"Bob: after media")
    expected.append("text")
    sender.wait_for_push(len(expected))
    page = sender.call("get_updates", after_seq=0, limit=64)
    assert [event.message.body.WhichOneof("content") for event in page.events] == expected
    assert page.events[-2].message.body.text.text == text
    assert sender.pushes == list(page.events)
    print("Mixed history, ordered push, multiline display, retry and subsequent reply passed.")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("jpeg", type=Path, nargs="?")
    parser.add_argument("width", type=int, nargs="?")
    parser.add_argument("height", type=int, nargs="?")
    parser.add_argument("wav", type=Path, nargs="?")
    parser.add_argument("--round-video", action="store_true", help="also check round.mp4 with opaque test bytes")
    parser.add_argument("--transport-only", action="store_true",
                        help="check all three types with opaque bytes and no input files")
    args = parser.parse_args()
    inputs = (args.jpeg, args.width, args.height, args.wav)
    if args.transport_only and any(value is not None for value in inputs):
        parser.error("--transport-only does not take input files or dimensions")
    if not args.transport_only and None in inputs:
        parser.error("provide jpeg width height wav, or use --transport-only")
    with tempfile.TemporaryDirectory() as temp:
        directory = Path(temp)
        frames = bindings(directory)
        (directory / "tools").mkdir()
        for file in ("launch_server.cmd", "launch_client_local.cmd", "tools/launch_demo.ps1"):
            shutil.copyfile(ROOT / file, directory / file)
        for file in ("ripple-server.exe", "ripple-cli.exe"):
            shutil.copyfile(ROOT / "target/release" / file, directory / file)
        check_demo.ROOT = directory
        with socket.socket() as listener:
            listener.bind(("127.0.0.1", 0))
            port = listener.getsockname()[1]
        env = dict(os.environ, RIPPLE_IP="127.0.0.1", RIPPLE_PORT=str(port),
                   RIPPLE_DEMO_ALLOW_PIPE="1", RIPPLE_CA="")
        server = check_demo.Console("launch_server.cmd", env=env)
        cli = sender = None
        try:
            server.wait_for(b"Ripple listening on")
            sender = Sender(frames, directory, port)
            sender.connect()
            challenge = sender.call("send_email_code", email="alice@example.test", operation_id=uuid.uuid4().bytes)
            code = server.wait_for(rb"Alice verification code: (\d{6})").group(1).decode()
            sender.access = sender.call("login", challenge_id=challenge.challenge_id,
                                        operation_id=uuid.uuid4().bytes, code=code).session.access_token
            cli = check_demo.Console("launch_client_local.cmd", "Bob", env=env)
            cli.send(server.wait_for(rb"Bob verification code: (\d{6})").group(1))
            cli.wait_for(b"Logged in as Bob")
            exercise(sender, cli, directory, args)
            sender.call("logout")
            cli.send(b"/quit")
            cli.wait_for(b"Signed out")
            if cli.process.wait(timeout=10):
                raise RuntimeError("Bad client exit status")
        finally:
            if sender:
                sender.close()
            if cli:
                cli.close()
            server.close()


if __name__ == "__main__":
    main()
