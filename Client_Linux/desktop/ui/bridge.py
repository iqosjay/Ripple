"""Local anonymous pipes keep RPC, session storage and blocking I/O outside GTK."""
import json
import queue
import subprocess
import threading
from time import monotonic

from widgets import GLib


class Bridge:
    def __init__(self, executable, receiver):
        self.receiver = receiver
        self.closed = False
        self.failed = False
        self.pending = {}
        self.outgoing = queue.Queue(maxsize=64)
        self.serial = 0
        self.process = subprocess.Popen([str(executable)], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        text=True, encoding="utf-8", close_fds=True)
        for callback in (self._read, self._write):
            threading.Thread(target=callback, daemon=True).start()

    def send(self, op, callback=None, **fields):
        self.serial += 1
        if not self.closed and not self.failed:
            try:
                self.outgoing.put_nowait(dict(fields, op=op, seq=self.serial))
                if callback:
                    self.pending[self.serial] = callback
                return
            except queue.Full:
                pass
        error = "连接进程不可用，请重新打开应用。" if self.failed else "操作过于频繁，请稍后重试。"
        event = dict(ok=False, event="result", op=op, error=error)
        if callback:
            callback(event)
        else:
            self.receiver(event)

    def _read(self):
        try:
            with self.process.stdout as stream:
                for line in stream:
                    event = json.loads(line)
                    if event.get("event") == "chat_action":
                        event["received"] = monotonic()
                    GLib.idle_add(self._deliver, event)
        except (OSError, ValueError):
            pass
        GLib.idle_add(self._stopped)

    def _write(self):
        try:
            with self.process.stdin as stream:
                while (cmd := self.outgoing.get()) is not None:
                    stream.write(json.dumps(cmd, ensure_ascii=False) + "\n")
                    stream.flush()
                    del cmd
        except (OSError, ValueError):
            pass

    def _deliver(self, event):
        if self.closed or self.failed:
            return
        callback = self.pending.pop(event.get("seq"), None)
        if callback:
            callback(event)
        else:
            self.receiver(event)

    def _stopped(self):
        if self.closed:
            return
        self.failed = True
        error = "连接进程已停止，请检查是否已打开另一个涟音窗口。"
        callbacks, self.pending = list(self.pending.values()), {}
        for callback in callbacks:
            callback(dict(ok=False, error=error))
        self.receiver(dict(event="auth", state="offline", error=error))

    def close(self):
        self.closed = True
        self.pending.clear()
        try:
            self.outgoing.put_nowait({"op": "quit"})
            self.outgoing.put_nowait(None)
        except queue.Full:
            self.process.terminate()
        try:
            self.process.wait(timeout=2)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait()
