import { encode, decode } from './wire.js';

// Credentials and the device secret are one atomic record. The wrapping key is
// non-exportable. Same-origin script still has access, so no remote script is loaded.
function store(mode, action, signal) {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open('ripple-web-delivery', 1);
    req.onupgradeneeded = () => req.result.createObjectStore('login');
    req.onerror = () => reject(req.error);
    req.onsuccess = () => {
      const db = req.result;
      let tx, result, failure;
      const abort = () => {
        try { tx.abort(); } catch { /* Already committed or aborted. */ }
      };
      const close = () => {
        signal?.removeEventListener('abort', abort);
        db.close();
      };
      const guard = callback => () => {
        try { callback(); }
        catch (error) { failure = error; abort(); }
      };
      try {
        signal?.throwIfAborted();
        tx = db.transaction('login', mode, { durability: 'strict' });
        signal?.addEventListener('abort', abort);
        tx.oncomplete = () => { close(); resolve(result?.result); };
        tx.onabort = () => { close(); reject(failure || tx.error || Error('本地写入已取消')); };
        guard(() => { result = action(tx.objectStore('login'), guard); })();
      } catch (error) { close(); reject(error); }
    };
  });
}

async function scope({ device, session }) {
  const identity = [location.origin, session.account.profile.user_id, ...device].join('/');
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(identity));
  return Array.from(new Uint8Array(digest), byte => byte.toString(16).padStart(2, '0')).join('');
}

// Refresh rotates the access token, but must retain the non-exportable local storage key.
export async function save(data) {
  const { device, secret, operation, session } = data;
  const fresh = !data.vaultKey;
  data.scope = await scope(data);
  const key = data.vaultKey ??= await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const blob = encode('Session', session);
  const bytes = new Uint8Array(64 + blob.length);
  bytes.set(device);
  bytes.set(secret, 16);
  bytes.set(operation, 48);
  bytes.set(blob, 64);
  try {
    const ciphertext = await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, key, bytes);
    await store('readwrite', table => {
      if (fresh) table.clear();
      return table.put({ key, iv, ciphertext, scope: data.scope }, 'current');
    });
  } finally {
    bytes.fill(0);
    blob.fill(0);
  }
}

export async function restore() {
  const row = await store('readonly', table => table.get('current'));
  if (!row) return null;
  const bytes = new Uint8Array(await crypto.subtle.decrypt({ name: 'AES-GCM', iv: row.iv }, row.key, row.ciphertext));
  try {
    const data = { device: bytes.slice(0, 16), secret: bytes.slice(16, 48), operation: bytes.slice(48, 64),
      session: decode('Session', bytes.subarray(64)), vaultKey: row.key };
    data.scope = await scope(data);
    if (data.scope !== row.scope) throw Error('本地会话与当前账号或设备不匹配');
    return data;
  } finally {
    bytes.fill(0);
  }
}

export const clear = () => store('readwrite', table => table.clear());

// Never await Web Crypto inside an IndexedDB transaction. Prepare the ciphertext in advance,
// then check the signed-in account, device and link in the same transaction as each write.
export function scoped(data, signal, mode, action) {
  return store(mode, (table, guard) => {
    let result;
    const login = table.get('current');
    login.onsuccess = guard(() => {
      if (!data.scope || login.result?.scope !== data.scope) throw Error('本地会话已变化');
      result = action(table, guard);
    });
    return { get result() { return result?.result; } };
  }, signal);
}

const binding = (data, id) => new TextEncoder().encode(data.scope + '/' + id);

export async function wrap(data, id, bytes) {
  const iv = crypto.getRandomValues(new Uint8Array(12));
  try {
    const ciphertext = await crypto.subtle.encrypt({ name: 'AES-GCM', iv, additionalData: binding(data, id) }, data.vaultKey, bytes);
    return { id, iv, ciphertext };
  } finally {
    bytes.fill(0);
  }
}

export async function unwrap(data, row) {
  const plain = await crypto.subtle.decrypt({
    name: 'AES-GCM', iv: row.iv, additionalData: binding(data, row.id)
  }, data.vaultKey, row.ciphertext);
  return new Uint8Array(plain);
}
