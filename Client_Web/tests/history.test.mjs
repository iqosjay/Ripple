import assert from 'node:assert/strict';
import test from 'node:test';
import { generateSecret, open, publicKey, seal } from '../public/encryption.js';
import { readCenter, reviewHistory } from '../public/history.js';
import { notificationRows } from '../public/notifications.js';
import { uuid } from '../public/rpc.js';

async function fixture() {
  const source = await generateSecret();
  const target = await generateSecret();
  const credentials = { secret: source, session: { account: { profile: { user_id: 10000 } } } };
  const source_key = await publicKey(source);
  const target_key = await publicKey(target);
  const devices = [{ platform: 6, public_key: source_key, login_ms: 1n },
    { platform: 2, public_key: target_key, login_ms: 3n }];
  const ticket = { ticket: uuid(), source: 6, target: 2, source_key, target_key,
    state: 1, created_ms: 1000n, expires_ms: 100000n, count: 0n };
  const response = state => ({ center: { devices, tickets: [{ ...ticket, state }] } });
  const center = await readCenter(credentials, response(1));
  return { source, target, credentials, ticket, response, center };
}

test('incoming requests and new-device alerts can be marked seen independently of decisions', async () => {
  const { center } = await fixture();
  const applications = [
    { category: 'groups', id: 'group/11/12', incoming: true, group: 11, time: 1 },
    { category: 'friends', id: 'friend/13', incoming: false, time: 2 }
  ];
  const rows = notificationRows({ center, applications }, new Map());
  assert.equal(rows.filter(item => item.unreadKey).length, 3);
  assert.deepEqual(rows.filter(item => item.pending).map(item => item.category), ['security', 'groups']);
  assert.ok(rows.find(item => item.id === 'friend/13').text.includes('等待'));
});

test('a changed request or a target browser cannot authorize history', async () => {
  const { credentials, target, ticket, response, center } = await fixture();
  const receive = { ...credentials, secret: target };
  const replacement = await publicKey(await generateSecret());
  const stale = structuredClone(response(1));
  stale.center.tickets[0].target_key = replacement;
  stale.center.devices[1].public_key = replacement;
  const calls = [];
  await assert.rejects(reviewHistory(credentials, async method => {
    calls.push(method);
    return stale;
  }, center.tickets[0], true));
  assert.deepEqual(calls, ['security_center']);
  assert.notDeepEqual(ticket.source_key, ticket.target_key);
  await assert.rejects(readCenter(receive, response(1)));
  const incoming = response(1);
  incoming.center.tickets[0].source = 2;
  incoming.center.tickets[0].target = 6;
  incoming.center.devices[0].platform = 2;
  incoming.center.devices[1].platform = 6;
  const targetView = await readCenter(receive, incoming);
  await assert.rejects(reviewHistory(receive, async () => incoming, targetView.tickets[0], true));
});

test('stopping a transfer discards the pending batch and cancels the exact request', async () => {
  const { credentials, ticket, response, center } = await fixture();
  const controller = new AbortController();
  const calls = [];
  const output = await reviewHistory(credentials, async (method, fields) => {
    calls.push(method);
    if (method === 'security_center') return response(1);
    assert.deepEqual(fields.ticket, ticket.ticket);
    if (method === 'review_history') return response(fields.approve ? 2 : 4);
    controller.abort();
    return { cursor: 1n, grants: [], messages: [] };
  }, center.tickets[0], true, () => {}, controller.signal);
  assert.deepEqual(calls, ['security_center', 'review_history', 'history_batch', 'review_history']);
  assert.equal(output.tickets[0].state, 4);
});

test('an invalid grant binding stops the batch without submitting the cursor', async () => {
  const { source, credentials, ticket, response, center } = await fixture();
  const context = { room: (10001n << 32n) | 10000n, author: 10000, operation: uuid() };
  const devices = [{ user_id: 10000, public_key: ticket.source_key },
    { user_id: 10001, public_key: await publicKey(await generateSecret()) }];
  devices.sort((a, b) => Buffer.compare(a.public_key, b.public_key));
  const sealed = await seal(source, context, devices, new TextEncoder().encode('test'));
  const message = { key: { conversation_id: context.room, message_id: 0n }, sender_id: context.author,
    client_message_id: context.operation, body: { sealed } };
  const calls = [];
  await assert.rejects(reviewHistory(credentials, async method => {
    calls.push(method);
    if (method === 'security_center') return response(1);
    if (method === 'review_history') return response(2);
    if (method === 'history_batch') return { cursor: 1n, grants: [], messages: [message] };
    return response(3);
  }, center.tickets[0], true, () => {}), /Invalid private message/);
  assert.deepEqual(calls, ['security_center', 'review_history', 'history_batch']);
});

test('a confirmed transfer advances empty batches and excludes corrupt or already readable messages', async () => {
  const { source, target, credentials, ticket, response, center } = await fixture();
  const text = new TextEncoder().encode('private');
  const author = 10001;
  const peer = await publicKey(await generateSecret());
  const devices = [{ user_id: author, public_key: peer }, { user_id: 10000, public_key: ticket.source_key }];
  const sort = (a, b) => Buffer.compare(a.public_key, b.public_key);
  const context = { room: (10001n << 32n) | 10000n, author: 10000, operation: uuid(), id: 9n };
  const valid = { key: { conversation_id: context.room, message_id: 9n }, client_message_id: context.operation,
    sender_id: 10000, body: { sealed: await seal(source, context, devices.sort(sort), text) } };
  const damaged = structuredClone(valid);
  damaged.key.message_id = 8n;
  damaged.body.sealed.ciphertext[0] ^= 1;
  const existing = structuredClone(valid);
  existing.key.message_id = 7n;
  existing.body.sealed = await seal(source, context,
    devices.concat({ user_id: 10000, public_key: ticket.target_key }).sort(sort), text);
  let cursor = 0n;
  let received;
  const output = await reviewHistory(credentials, async (method, fields) => {
    if (method === 'security_center') return response(1);
    assert.deepEqual(fields.ticket, ticket.ticket);
    if (method === 'review_history') return response(2);
    if (method === 'history_batch') {
      cursor++;
      return { cursor, grants: [], messages: cursor === 1n ? [] : [existing, damaged, valid] };
    }
    assert.equal(method, 'submit_history');
    assert.equal(fields.cursor, cursor);
    assert.equal(fields.grants.length, cursor === 1n ? 0 : 1);
    if (cursor === 1n) return response(2);
    received = fields.grants[0];
    return response(3);
  }, center.tickets[0], true, () => {});
  assert.equal(output.tickets[0].state, 3);
  assert.equal(cursor, 2n);
  assert.deepEqual(await open(target, context, valid.body.sealed, received), text);
});
