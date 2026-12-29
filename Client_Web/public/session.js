import { encode, decode } from './wire.js';

// Credentials and the device secret are one atomic record. The wrapping key is
// non-exportable. Same-origin script still has access, so no remote script is loaded.
function store(mode, action) {
  return new Promise((resolve, reject) => {
    const req = indexedDB.open('ripple-web', 1);
    req.onupgradeneeded = () => req.result.createObjectStore('login');
    req.onerror = () => reject(req.error);
    req.onsuccess = () => {
      const db = req.result;
      try {
        const tx = db.transaction('login', mode);
        const result = action(tx.objectStore('login'));
        tx.oncomplete = () => { db.close(); resolve(result.result); };
        tx.onabort = () => { db.close(); reject(tx.error); };
      } catch (error) {
        db.close();
        reject(error);
      }
    };
  });
}

export async function save({ device, secret, operation, session }) {
  const key = await crypto.subtle.generateKey({ name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const blob = encode('Session', session);
  const bytes = new Uint8Array(64 + blob.length);
  bytes.set(device);
  bytes.set(secret, 16);
  bytes.set(operation, 48);
  bytes.set(blob, 64);
  try {
    const ciphertext = await crypto.subtle.encrypt({ name: 'AES-GCM', iv }, key, bytes);
    await store('readwrite', table => table.put({ key, iv, ciphertext }, 'current'));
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
    return { device: bytes.slice(0, 16), secret: bytes.slice(16, 48), operation: bytes.slice(48, 64),
      session: decode('Session', bytes.subarray(64)) };
  } finally {
    bytes.fill(0);
  }
}

export const clear = () => store('readwrite', table => table.clear());
