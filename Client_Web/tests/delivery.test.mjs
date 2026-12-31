import assert from 'node:assert/strict';
import test from 'node:test';
import { sendResult, validatePage } from '../public/delivery.js';
import { roomId } from '../public/messages.js';
import { decode, encode } from '../public/wire.js';

const me = 13;
const peer = 21;
const operation = crypto.getRandomValues(new Uint8Array(16));
const request = { conversation_id: roomId(me, peer), client_message_id: operation };
const key = { conversation_id: request.conversation_id, message_id: 3n };
const response = { state: 1, client_message_id: operation, failure: 0, created_at: 0n };

test('accepted, committed, failed and missing operations have distinct response contracts', () => {
  assert.equal(sendResult(request, response, false).stage, 'accepted');
  const committed = { ...response, state: 2, key, created_at: 125n };
  assert.equal(sendResult(request, committed, true).stage, 'sent');
  assert.equal(sendResult(request, { ...response, state: 3, failure: 105 }, false).stage, 'failed');
  assert.equal(sendResult(request, { ...response, state: 4 }, true).stage, 'missing');
  for (const invalid of [
    { ...response, state: 4 }, { ...response, state: 3 }, { ...response, state: 2 },
    { ...response, key }, { ...response, created_at: 125n }, { ...response, client_message_id: new Uint8Array() },
    { ...committed, key: { ...key, conversation_id: roomId(me, 30) } }
  ]) assert.throws(() => sendResult(request, invalid, false));
});

test('sync requires an unbroken account prefix and independently keyed receipts', () => {
  const events = [
    { sync_seq: 17n, suppressed: {} },
    { sync_seq: 18n, receipt: { receipt: { key, user_id: peer, delivered_at: 1n } } },
    { sync_seq: 19n, deleted: { conversation_id: key.conversation_id, message_ids: [3n] } }
  ];
  const page = decode('GetUpdatesResponse', encode('GetUpdatesResponse', { events, through_seq: 19n, has_more: true }));
  validatePage(me, 16n, page);
  assert.throws(() => validatePage(34, 16n, page));
  assert.throws(() => validatePage(me, 17n, page));
  assert.throws(() => validatePage(me, 16n, { ...page, through_seq: 20n }));
  assert.throws(() => validatePage(me, 16n, { ...page, events: [events[0], events[2]] }));
  assert.throws(() => validatePage(me, 16n, { ...page, events: [], through_seq: 16n }));
  delete page.events[1].receipt.receipt.key;
  assert.throws(() => validatePage(me, 16n, page));
});
