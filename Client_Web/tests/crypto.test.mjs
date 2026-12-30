import assert from "node:assert/strict";
import test from "node:test";
import { Aes256Gcm, CipherSuite, DhkemX25519HkdfSha256, HkdfSha256 } from "@hpke/core";
import { generateSecret, open, publicKey, seal, transferGrant, verificationCode } from "../public/encryption.js";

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

test("all twelve enrolled devices can read one message but a new login cannot", async () => {
  const { context, secrets, devices } = await setup(12);
  const sent = await seal(secrets[0], context, devices, body);
  assert.equal(sent.keys.length, 12);
  assert.equal(sent.ciphertext.length, body.length + 28);
  assert.equal(sent.file_id.length, 0);
  for (const key of secrets) {
    assert.deepEqual(await open(key, context, sent), body);
  }
  await assert.rejects(open(await generateSecret(), context, sent), { code: "MISSING_KEY" });
});

test("a list with more than six devices on either account is invalid", async () => {
  const { context, secrets, devices } = await setup(13);
  await assert.rejects(seal(secrets[0], context, devices, body));
  devices.splice(devices.findIndex(device => device.user_id === 42), 1);
  await assert.rejects(seal(secrets[0], context, devices, body));
});

test("the safety fingerprint binds the account, ticket and both devices in order", async () => {
  // Fixed cross-client vector shared by the native client.
  assert.equal(await verificationCode(42, {
    ticket: Buffer.from("00000000000040008000000000000000", "hex"),
    source_key: new Uint8Array(32).fill(1), target_key: new Uint8Array(32).fill(2),
  }), "1334 F331 1A96");
  const keys = { ticket: operation(), source_key: await publicKey(await generateSecret()),
    target_key: await publicKey(await generateSecret()) };
  const original = await verificationCode(42, keys);
  const data = Buffer.concat([Buffer.from("Ripple/history/verify-v1"), Buffer.from([0, 0, 0, 42]),
    keys.ticket, keys.source_key, keys.target_key]);
  const digest = Buffer.from(await crypto.subtle.digest("SHA-256", data)).toString("hex").slice(0, 12);
  assert.equal(original, digest.toUpperCase().match(/.{4}/g).join(" "));
  assert.notEqual(original, await verificationCode(43, keys));
  assert.notEqual(original, await verificationCode(42, { ...keys, ticket: operation() }));
  assert.notEqual(original, await verificationCode(42, { ...keys, source_key: keys.target_key, target_key: keys.source_key }));
  await assert.rejects(verificationCode(42, { ...keys, source_key: keys.target_key }));
});

test("an attachment grant authenticates its file ID even when the browser cannot preview that file", async () => {
  const { context, secrets, devices } = await setup();
  const sender_key = await publicKey(secrets[0]);
  const file_id = operation();
  const info = Buffer.from("Ripple/Layer1/private/HPKE-v1");
  const aad = Buffer.concat([info, Buffer.from("010000002a0000001700000017", "hex"), context.operation,
    sender_key, Buffer.from([2]), ...devices.map(d => d.public_key), file_id]);
  const kem = new DhkemX25519HkdfSha256();
  const native = new CipherSuite({ kem, kdf: new HkdfSha256(), aead: new Aes256Gcm() });
  const material = crypto.getRandomValues(new Uint8Array(32));
  const keys = await Promise.all(devices.map(async ({ public_key }) => {
    const { enc, ct } = await native.seal({ info, recipientPublicKey: await kem.deserializePublicKey(public_key),
      senderKey: await kem.deserializePrivateKey(secrets[0]) }, material, aad);
    return { public_key, encapsulated: new Uint8Array(enc), wrapped_key: new Uint8Array(ct) };
  }));
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const key = await crypto.subtle.importKey("raw", material, "AES-GCM", false, ["encrypt"]);
  const ct = await crypto.subtle.encrypt({ name: "AES-GCM", iv, additionalData: aad }, key, body);
  const sealed = { sender_key, keys, file_id, ciphertext: Buffer.concat([iv, new Uint8Array(ct)]) };
  const target = await generateSecret();
  const ticket = operation();
  const source_key = await publicKey(secrets[1]);
  const target_key = await publicKey(target);
  const approval = { state: 2, ticket, source_key, target_key };
  const message = { key: { conversation_id: context.room, message_id: 45n }, sender_id: context.author,
    client_message_id: context.operation, body: { sealed } };
  const grant = await transferGrant(secrets[1], 42, approval, message);
  const bound = Buffer.concat([aad, Buffer.from("000000000000002d", "hex"), ticket, source_key, target_key]);
  const received = await native.open({
    recipientKey: await kem.deserializePrivateKey(target),
    senderPublicKey: await kem.deserializePublicKey(source_key),
    enc: grant.encapsulated, info: Buffer.from("Ripple/history/grant-v1"),
  }, grant.wrapped_key, bound);
  assert.deepEqual(new Uint8Array(received), material);
  sealed.file_id = operation();
  await assert.rejects(transferGrant(secrets[1], 42, approval, message));
});

test("an approved history grant works for just one message and can be re-authorized", async () => {
  const { context, secrets, devices } = await setup();
  const sealed = await seal(secrets[0], context, devices, body);
  const original = structuredClone(sealed);
  const target = await generateSecret();
  const other = await generateSecret();
  const approval = { state: 2, ticket: operation(), source_key: await publicKey(secrets[1]), target_key: await publicKey(target) };
  const message = { key: { conversation_id: context.room, message_id: 45n }, sender_id: context.author,
    client_message_id: context.operation, body: { sealed } };
  const grant = await transferGrant(secrets[1], 42, approval, message);
  const read = { ...context, id: 45n };
  assert.deepEqual(await open(target, read, sealed, grant), body);
  assert.deepEqual(sealed, original);
  assert.equal(grant.wrapped_key.length, 48);
  await assert.rejects(open(other, read, sealed, grant));
  await assert.rejects(open(target, read, sealed, { ...grant, ticket: operation() }));
  await assert.rejects(open(target, { ...read, id: 46n }, sealed, { ...grant, key: { ...message.key, message_id: 46n } }));
  await assert.rejects(transferGrant(secrets[0], 23, approval, message));
  await assert.rejects(transferGrant(secrets[1], 99, approval, message));
  await assert.rejects(transferGrant(secrets[1], 42, { ...approval, state: 1 }, message));
  const next = { ...approval, ticket: operation(), source_key: approval.target_key, target_key: await publicKey(other) };
  const forwarded = await transferGrant(target, 42, next, message, grant);
  assert.deepEqual(await open(other, read, sealed, forwarded), body);
  sealed.ciphertext[0] ^= 1;
  await assert.rejects(transferGrant(secrets[1], 42, approval, message));
  await assert.rejects(open(target, read, sealed, grant));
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
