import assert from "node:assert/strict";
import test from "node:test";
import { Aes256Gcm, CipherSuite, DhkemX25519HkdfSha256, HkdfSha256 } from "@hpke/core";
import { generateSecret, open, publicKey, seal } from "../public/encryption.js";

const body = new TextEncoder().encode("Hello, 🌊\n第二行");

function operation() {
  return new Uint8Array(Buffer.from(crypto.randomUUID().replaceAll("-", ""), "hex"));
}

async function setup(count = 2) {
  const context = { room: (42n << 32n) | 23n, author: 23, operation: operation() };
  const secrets = await Promise.all(Array.from({ length: count }, generateSecret));
  const devices = await Promise.all(secrets.map(async (key, i) => ({
    user_id: i % 2 ? 42 : 23, public_key: await publicKey(key),
  })));
  devices.sort((a, b) => Buffer.compare(a.public_key, b.public_key));
  return { context, secrets, devices };
}

test("all ten enrolled devices can read one message but a new login cannot", async () => {
  const { context, secrets, devices } = await setup(10);
  const sent = await seal(secrets[0], context, devices, body);
  assert.equal(sent.keys.length, 10);
  assert.equal(sent.ciphertext.length, body.length + 28);
  assert.equal(sent.file_id.length, 0);
  for (const key of secrets) {
    assert.deepEqual(await open(key, context, sent), body);
  }
  await assert.rejects(open(await generateSecret(), context, sent), { code: "MISSING_KEY" });
});

test("a list with more than five devices on either account is invalid", async () => {
  const { context, secrets, devices } = await setup(11);
  await assert.rejects(seal(secrets[0], context, devices, body));
  devices.splice(devices.findIndex(device => device.user_id === 42), 1);
  await assert.rejects(seal(secrets[0], context, devices, body));
});

test("native Web Crypto X25519 accepts the Rust big-endian private-message context", async () => {
  const { context, secrets, devices } = await setup();
  const sent = await seal(secrets[0], context, devices, body);
  const info = Buffer.from("Ripple/Layer1/private/HPKE-v1");
  // Purpose 1, room(23, 42), author 23, UUID, sender, count and sorted keys.
  const aad = Buffer.concat([
    info, Buffer.from("010000002a0000001700000017", "hex"), context.operation,
    sent.sender_key, Buffer.from([2]), ...devices.map(k => k.public_key),
  ]);
  const kem = new DhkemX25519HkdfSha256();
  const native = new CipherSuite({ kem, kdf: new HkdfSha256(), aead: new Aes256Gcm() });
  const slot = sent.keys[devices.findIndex(d => d.user_id === 42)];
  const material = await native.open({
    recipientKey: await kem.deserializePrivateKey(secrets[1]),
    senderPublicKey: await kem.deserializePublicKey(sent.sender_key),
    enc: slot.encapsulated, info,
  }, slot.wrapped_key, aad);
  const key = await crypto.subtle.importKey("raw", material, "AES-GCM", false, ["decrypt"]);
  const data = await crypto.subtle.decrypt({
    name: "AES-GCM", iv: sent.ciphertext.slice(0, 12), additionalData: aad,
  }, key, sent.ciphertext.slice(12));
  assert.deepEqual(new Uint8Array(data), body);
});

test("metadata, recipient changes and corrupted ciphertext cannot yield plaintext", async () => {
  const { context, secrets, devices } = await setup(3);
  const sent = await seal(secrets[0], context, devices, body);
  const again = await seal(secrets[0], context, devices, body);
  assert.notDeepEqual(sent.ciphertext, again.ciphertext);
  for (const change of [{ room: (43n << 32n) | 23n }, { author: 42 }, { operation: operation() }]) {
    await assert.rejects(open(secrets[1], { ...context, ...change }, sent));
  }
  const extra = await publicKey(secrets[2]);
  const withoutExtra = sent.keys.filter(slot => Buffer.compare(slot.public_key, extra) !== 0);
  await assert.rejects(open(secrets[1], context, { ...sent, keys: withoutExtra }));
  for (const field of ["encapsulated", "wrapped_key", "ciphertext"]) {
    const changed = structuredClone(sent);
    const slot = changed.keys[devices.findIndex(k => k.user_id === 42)];
    (slot[field] ?? changed[field])[0] ^= 1;
    await assert.rejects(open(secrets[1], context, changed));
  }
  await assert.rejects(open(secrets[1], context, { ...sent, file_id: operation() }));
});

test("reject malformed or unrelated device rosters and enforce the native body limit", async () => {
  const { context, secrets, devices } = await setup(3);
  for (const rows of [
    devices.slice().reverse(), [...devices, devices[2]],
    devices.filter(k => k.user_id === 23),
    devices.map(k => k.user_id === 42 ? { ...k, user_id: 51 } : k),
  ]) {
    await assert.rejects(seal(secrets[0], context, rows, body));
  }
  const data = new Uint8Array(4772);
  const sent = await seal(secrets[0], context, devices, data);
  assert.deepEqual(await open(secrets[1], context, sent), data);
  await assert.rejects(seal(secrets[0], context, devices, new Uint8Array(4773)));
  await assert.rejects(seal(secrets[0], { ...context, room: 42n }, devices, body));
  await assert.rejects(seal(secrets[0], { ...context, operation: new Uint8Array(16) }, devices, body));
});
