"""Local Android wire client shared by the email integration suites."""

import hashlib
from pathlib import Path
import socket
import ssl
import struct
import sys
import uuid

ROOT = Path(__file__).resolve().parents[2]
CHUNK = 65536


sys.path.insert(0, str(ROOT / "Protocol/tests"))
from rl_codec import bindings


class Sender:
    """A disposable Android-platform wire client. No phone or external service is involved."""

    def __init__(self, frames, directory, port):
        self.frames = frames
        self.layer = frames.layer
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
        self.hello = self.call("hello", client_version="0.1.1",
                               supports_message_events=True,
                               device={"device_id": self.device, "platform": "PLATFORM_ANDROID"})
        assert self.hello.layer == self.layer

    def read_packet(self):
        size, = struct.unpack(">I", self.connection.read(4))
        assert 0 < size <= 1024 * 1024
        packet = self.frames.decode("Frame", self.connection.read(size), self.layer)
        if packet.has("event"):
            assert packet.request_id == 0
            self.pushes.append(packet.event)
        return packet

    def call(self, method, **fields):
        self.counter += 1
        request = dict(request_id=self.counter)
        if method == "hello":
            request["invoke_with_layer"] = dict(layer=self.layer, query=fields)
        else:
            request["request"] = {method: fields}
        body = self.frames.encode("Frame", request, self.layer)
        self.connection.write(struct.pack(">I", len(body)) + body)
        self.connection.flush()
        while True:
            packet = self.read_packet()
            if packet.has("event"):
                continue
            assert packet.request_id == self.counter
            assert packet.response.has(method), (method, packet.response.error.code)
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
