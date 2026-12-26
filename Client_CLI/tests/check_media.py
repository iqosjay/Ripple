"""Local Android wire client shared by the email integration suites."""

import hashlib
import os
from pathlib import Path
import socket
import ssl
import struct
import subprocess
import sys
import uuid

ROOT = Path(__file__).resolve().parents[2]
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
