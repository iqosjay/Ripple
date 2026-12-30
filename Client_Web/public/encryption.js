import { Aes256Gcm, CipherSuite, HkdfSha256 } from "@hpke/core";
import { DhkemX25519HkdfSha256, X25519 } from "@hpke/dhkem-x25519";

// The private-message envelope retains its own version across RL layer upgrades.
const info = new TextEncoder().encode("Ripple/Layer1/private/HPKE-v1");
const grantInfo = new TextEncoder().encode("Ripple/history/grant-v1");
const verifyInfo = new TextEncoder().encode("Ripple/history/verify-v1");
const kem = new DhkemX25519HkdfSha256();
const curve = new X25519(new HkdfSha256());
const suite = new CipherSuite({ kem, kdf: new HkdfSha256(), aead: new Aes256Gcm() });
const MAX_PLATFORMS = 6;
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
function checkUUID(bytes) {
  check(sized(bytes, 16) && (bytes[6] & 0xf0) === 0x40 && (bytes[8] & 0xc0) === 0x80);
}

function authenticatedData({ room, author, operation }, sender, keys, file = new Uint8Array()) {
  checkUUID(operation);
  if (!sized(file, 0)) checkUUID(file);
  checkKey(sender);
  check(Array.isArray(keys) && keys.length >= 2 && keys.length <= MAX_DEVICES);
  const data = new Uint8Array(info.length + 1 + 8 + 4 + 16 + 32 + 1 + keys.length * 32 + file.length);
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
  data.set(file, offset);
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

function historyBinding({ ticket, source_key: source }, target) {
  checkUUID(ticket);
  checkKey(source);
  checkKey(target);
  check(comparePublicKeys(source, target) !== 0);
  return new Uint8Array([...ticket, ...source, ...target]);
}

export async function verificationCode(account, transfer) {
  check(Number.isInteger(account) && account > 1 && account <= 0x7fff_ffff);
  const uid = new Uint8Array(4);
  new DataView(uid.buffer).setInt32(0, account);
  const bytes = new Uint8Array([...verifyInfo, ...uid, ...historyBinding(transfer, transfer.target_key)]);
  const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", bytes));
  return Array.from(digest.slice(0, 6), n => n.toString(16).padStart(2, '0'))
    .join('').toUpperCase().match(/.{4}/g).join(' ');
}

function grantData(aad, id, transfer, target) {
  check(typeof id === 'bigint' && id > 0n && id <= 0x7fff_ffff_ffff_ffffn);
  const mid = new Uint8Array(8);
  new DataView(mid.buffer).setBigInt64(0, id);
  return new Uint8Array([...aad, ...mid, ...historyBinding(transfer, target)]);
}

export class UnreadableHistoryMessage extends Error {}

// Authenticate the original ciphertext before displaying it or transferring its content key.
// The original envelope (including its authenticated recipient list) stays byte-for-byte intact.
async function decrypt(secret, context, envelope, grant, use) {
  peerOf(context);
  const { sender_key: sender, keys, ciphertext, file_id: file } = envelope;
  check(ciphertext instanceof Uint8Array);
  check(ciphertext.length > NONCE_SIZE + TAG_SIZE && ciphertext.length <= MAX_CIPHERTEXT);
  const aad = authenticatedData(context, sender, keys, file);
  check(keys.every(slot => sized(slot.encapsulated, 32) && sized(slot.wrapped_key, 48)));
  const local = await publicKey(secret);
  const direct = keys.find(item => comparePublicKeys(item.public_key, local) === 0);
  if (!direct && !grant) {
    throw Object.assign(new Error("Message unavailable on this device"), { code: "MISSING_KEY" });
  }
  if (!direct) {
    check(grant.key?.message_id === context.id && grant.key.conversation_id === context.room);
    check(sized(grant.encapsulated, 32) && sized(grant.wrapped_key, 48));
  }
  const slot = direct ?? grant;
  const binding = direct ? aad : grantData(aad, context.id, grant, local);
  const recipientKey = await kem.deserializePrivateKey(secret);
  const senderPublicKey = await kem.deserializePublicKey(direct ? sender : grant.source_key);
  const unreadable = error => {
    if (!use) throw error;
    throw new UnreadableHistoryMessage("Cannot authenticate the source message", { cause: error });
  };
  const material = new Uint8Array(await suite.open({
    recipientKey, senderPublicKey, enc: slot.encapsulated, info: direct ? info : grantInfo,
  }, slot.wrapped_key, binding).catch(unreadable));
  try {
    check(sized(material, 32));
    const key = await crypto.subtle.importKey("raw", material, "AES-GCM", false, ["decrypt"]);
    const iv = ciphertext.subarray(0, NONCE_SIZE);
    const encrypted = ciphertext.subarray(NONCE_SIZE);
    const bytes = new Uint8Array(await crypto.subtle.decrypt({ name: "AES-GCM", iv, additionalData: aad }, key, encrypted).catch(unreadable));
    if (!use) return bytes;
    bytes.fill(0);
    return await use(material, aad, local);
  } finally {
    material.fill(0);
  }
}

export async function open(secret, context, envelope, grant) {
  check(sized(envelope.file_id, 0));
  return decrypt(secret, context, envelope, grant);
}

export async function transferGrant(secret, account, transfer, message, prior) {
  const { source_key, target_key, ticket } = transfer;
  const { key, sender_id: author, client_message_id: operation } = message;
  const context = { room: key.conversation_id, id: key.message_id, author, operation };
  const peer = peerOf(context);
  check(account === author || account === peer);
  check(transfer.state === 2);
  return decrypt(secret, context, message.body.sealed, prior, async (material, aad, local) => {
    const binding = grantData(aad, context.id, transfer, target_key);
    check(comparePublicKeys(source_key, local) === 0);
    const recipientPublicKey = await kem.deserializePublicKey(target_key);
    const senderKey = await kem.deserializePrivateKey(secret);
    const { enc, ct } = await suite.seal({ recipientPublicKey, senderKey, info: grantInfo }, material, binding);
    return { key, ticket, source_key, encapsulated: new Uint8Array(enc), wrapped_key: new Uint8Array(ct) };
  });
}
