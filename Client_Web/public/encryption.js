import { Aes256Gcm, CipherSuite, HkdfSha256 } from "@hpke/core";
import { DhkemX25519HkdfSha256, X25519 } from "@hpke/dhkem-x25519";

// The private-message envelope retains its own version across RL layer upgrades.
const info = new TextEncoder().encode("Ripple/Layer1/private/HPKE-v1");
const kem = new DhkemX25519HkdfSha256();
const curve = new X25519(new HkdfSha256());
const suite = new CipherSuite({ kem, kdf: new HkdfSha256(), aead: new Aes256Gcm() });
const MAX_PLATFORMS = 5;
const MAX_DEVICES = MAX_PLATFORMS * 2;
const MAX_CIPHERTEXT = 4800;
const NONCE_SIZE = 12;
const TAG_SIZE = 16;

function check(valid) {
  if (!valid) {
    throw new Error("Invalid private message");
  }
}

function sized(bytes, length) {
  return bytes instanceof Uint8Array && bytes.length === length;
}

function checkKey(bytes) {
  check(sized(bytes, 32) && bytes.some(value => value !== 0));
}

function comparePublicKeys(a, b) {
  for (let i = 0; i < 32; ++i) {
    if (a[i] !== b[i]) {
      return a[i] - b[i];
    }
  }
  return 0;
}

export async function generateSecret() {
  const key = await kem.generateKeyPair();
  return new Uint8Array(await kem.serializePrivateKey(key.privateKey));
}

export async function publicKey(secret) {
  checkKey(secret);
  const key = await curve.derivePublicKey(await kem.deserializePrivateKey(secret));
  return new Uint8Array(await kem.serializePublicKey(key));
}

function peerOf({ room, author }) {
  check(typeof room === "bigint" && room > 0n && room <= 0x7fff_ffff_ffff_ffffn);
  const lo = Number(room & 0xffff_ffffn);
  const hi = Number(room >> 32n);
  check(lo > 1 && lo < hi && (lo === author || hi === author));
  return lo === author ? hi : lo;
}

// Match Client_Core/src/private/envelope.rs. The authenticated integers here are
// big-endian even though the enclosing RL record uses little-endian integers.
function authenticatedData({ room, author, operation }, sender, keys) {
  check(sized(operation, 16) && (operation[6] & 0xf0) === 0x40 && (operation[8] & 0xc0) === 0x80);
  checkKey(sender);
  check(Array.isArray(keys) && keys.length >= 2 && keys.length <= MAX_DEVICES);
  const data = new Uint8Array(info.length + 1 + 8 + 4 + 16 + 32 + 1 + keys.length * 32);
  const view = new DataView(data.buffer);
  data.set(info);
  let offset = info.length;
  data[offset] = 1; // A message, never a draft.
  ++offset;
  view.setBigInt64(offset, room);
  offset += 8;
  view.setInt32(offset, author);
  offset += 4;
  data.set(operation, offset);
  offset += operation.length;
  data.set(sender, offset);
  offset += sender.length;
  data[offset] = keys.length;
  ++offset;
  let previous;
  for (const { public_key: key } of keys) {
    checkKey(key);
    check(!previous || comparePublicKeys(previous, key) < 0);
    data.set(key, offset);
    offset += key.length;
    previous = key;
  }
  check(keys.some(slot => comparePublicKeys(slot.public_key, sender) === 0));
  return data;
}

export async function seal(secret, context, devices, bytes) {
  const peer = peerOf(context);
  check(bytes instanceof Uint8Array && bytes.length > 0 && bytes.length + NONCE_SIZE + TAG_SIZE <= MAX_CIPHERTEXT);
  const sender = await publicKey(secret);
  const aad = authenticatedData(context, sender, devices);
  check(devices.every(device => device.user_id === context.author || device.user_id === peer));
  const peerCount = devices.filter(device => device.user_id === peer).length;
  check(peerCount > 0 && peerCount <= MAX_PLATFORMS && devices.length - peerCount <= MAX_PLATFORMS);
  check(devices.some(device => device.user_id === context.author && comparePublicKeys(device.public_key, sender) === 0));
  const senderKey = await kem.deserializePrivateKey(secret);
  const material = crypto.getRandomValues(new Uint8Array(32));
  try {
    const keys = [];
    for (const { public_key: key } of devices) {
      const recipientPublicKey = await kem.deserializePublicKey(key);
      const { enc, ct } = await suite.seal({ recipientPublicKey, senderKey, info }, material, aad);
      keys.push({ public_key: key.slice(), encapsulated: new Uint8Array(enc), wrapped_key: new Uint8Array(ct) });
    }
    const iv = crypto.getRandomValues(new Uint8Array(NONCE_SIZE));
    const key = await crypto.subtle.importKey("raw", material, "AES-GCM", false, ["encrypt"]);
    const encrypted = await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: aad }, key, bytes);
    const ciphertext = new Uint8Array(NONCE_SIZE + encrypted.byteLength);
    ciphertext.set(iv);
    ciphertext.set(new Uint8Array(encrypted), NONCE_SIZE);
    return { sender_key: sender, keys, ciphertext, file_id: new Uint8Array() };
  } finally {
    material.fill(0);
  }
}

export async function open(secret, context, { sender_key: sender, keys, ciphertext, file_id: file }) {
  peerOf(context);
  check(sized(file, 0) && ciphertext instanceof Uint8Array);
  check(ciphertext.length > NONCE_SIZE + TAG_SIZE && ciphertext.length <= MAX_CIPHERTEXT);
  const aad = authenticatedData(context, sender, keys);
  check(keys.every(slot => sized(slot.encapsulated, 32) && sized(slot.wrapped_key, 48)));
  const local = await publicKey(secret);
  const slot = keys.find(item => comparePublicKeys(item.public_key, local) === 0);
  if (!slot) {
    throw Object.assign(new Error("Message unavailable on this device"), { code: "MISSING_KEY" });
  }
  const recipientKey = await kem.deserializePrivateKey(secret);
  const senderPublicKey = await kem.deserializePublicKey(sender);
  const material = new Uint8Array(await suite.open({
    recipientKey, senderPublicKey, enc: slot.encapsulated, info,
  }, slot.wrapped_key, aad));
  try {
    check(sized(material, 32));
    const key = await crypto.subtle.importKey("raw", material, "AES-GCM", false, ["decrypt"]);
    const iv = ciphertext.subarray(0, NONCE_SIZE);
    const encrypted = ciphertext.subarray(NONCE_SIZE);
    return new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv, additionalData: aad }, key, encrypted));
  } finally {
    material.fill(0);
  }
}
