import { decode, encode, layer, limit } from './wire.js';

const failures = {
  1: '请检查输入内容', 2: '服务端暂不支持此协议', 3: '服务端暂不支持此操作',
  5: '操作过于频繁，请稍后再试', 6: '服务暂时不可用', 7: '服务暂时不可用',
  100: '邮箱或密码不正确', 102: '此浏览器的登录已失效，请重新登录',
  103: '没有操作权限', 104: '联系人或会话不存在', 105: '设备列表已变化，请重试',
  200: '对方不是你的好友', 201: '你已不在此群聊中', 202: '群聊已解散'
};

export const uuid = () => {
  const bytes = crypto.getRandomValues(new Uint8Array(16));
  bytes[6] = (bytes[6] & 15) | 64;
  bytes[8] = (bytes[8] & 63) | 128;
  return bytes;
};

export class NetworkError extends Error {
  constructor() { super('暂时无法连接涟音服务'); }
}

export class Link {
  #socket;
  #requests = new Map();
  #next = 0n;
  #timer;
  #closed = false;

  async connect(device, onEvent, onClose) {
    if (location.protocol !== 'https:') throw Error('请使用 HTTPS 打开涟音');
    const url = new URL('/ripple/web/rpc', location.href);
    url.protocol = 'wss:';
    const ws = this.#socket = new WebSocket(url, 'ripple.rl');
    ws.binaryType = 'arraybuffer';
    await new Promise((resolve, reject) => {
      const timeout = setTimeout(() => this.close(), 9000);
      ws.onopen = () => { clearTimeout(timeout); resolve(); };
      ws.onclose = () => {
        clearTimeout(timeout);
        reject(new NetworkError());
        this.close();
        onClose();
      };
      ws.onmessage = ({ data }) => {
        if (this.#closed) return;
        try {
          const frame = decode('Frame', new Uint8Array(data));
          if (frame.request_id === 0n && frame.event) {
            onEvent(frame.event);
            return;
          }
          const pending = this.#requests.get(frame.request_id);
          if (!pending) throw new NetworkError();
          const { name, resolve, reject, timer } = pending;
          const result = name === 'ping' ? frame.pong : frame.response?.[name];
          const failure = frame.response?.error;
          if (!result && !failure) throw new NetworkError();
          clearTimeout(timer);
          this.#requests.delete(frame.request_id);
          if (failure) reject(Object.assign(Error(failures[failure.code] || '操作未完成，请重试'), { code: failure.code }));
          else resolve(result);
        } catch {
          this.close();
        }
      };
    });
    const hello = await this.call('hello', { device: { device_id: device, platform: 6 },
      client_version: 'web-0.1.0', supports_message_events: true });
    if (hello.layer !== layer || hello.max_frame_bytes !== limit) throw Error('服务端协议不匹配');
    this.timeOffset = Number(hello.server_time) - Date.now();
    this.#timer = setInterval(() => {
      this.call('ping').catch(() => this.close());
    }, Math.max(5000, Math.min(30000, hello.heartbeat_interval_ms)));
  }

  call(name, fields = {}) {
    if (this.#closed || this.#socket?.readyState !== WebSocket.OPEN) return Promise.reject(new NetworkError());
    const id = ++this.#next;
    const packet = name === 'hello' ? { invoke_with_layer: { layer, query: fields } }
      : name === 'ping' ? { ping: {} } : { request: { [name]: fields } };
    const bytes = encode('Frame', { request_id: id, ...packet });
    return new Promise((resolve, reject) => {
      if (this.#requests.size >= 64 || this.#socket.bufferedAmount > limit * 2) {
        this.close();
        reject(new NetworkError());
        return;
      }
      const timer = setTimeout(() => this.close(), 18000);
      this.#requests.set(id, { name, resolve, reject, timer });
      try { this.#socket.send(bytes); } catch { this.close(); }
    });
  }

  close() {
    if (this.#closed) return;
    this.#closed = true;
    clearInterval(this.#timer);
    this.#socket?.close();
    for (const { reject, timer } of this.#requests.values()) {
      clearTimeout(timer);
      reject(new NetworkError());
    }
    this.#requests.clear();
  }
}
