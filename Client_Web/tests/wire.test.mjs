import assert from 'node:assert/strict';
import test from 'node:test';
import { encode, decode, limit } from '../public/wire.js';

test('WebSocket carries the native RL ping body without its stream prefix', () => {
  const ping = { request_id: 1n, ping: {} };
  const wire = encode('Frame', ping);
  assert.equal(Buffer.from(wire).toString('hex'), '6075c6990100000000000000875c7e300570e3e4');
  assert.deepEqual(decode('Frame', wire), ping);
  assert.throws(() => decode('Frame', wire.slice(0, -1)));
  assert.throws(() => decode('Frame', Uint8Array.of(...wire, 0)));
  assert.throws(() => encode('Frame', { ...ping, pong: {} }));
});

test('large conversation IDs stay exact and unsupported numbers fail', () => {
  const key = { conversation_id: 0x7fff_ffff_ffff_fffen, message_id: 0x2424_4848_1111_3333n };
  assert.deepEqual(decode('MessageKey', encode('MessageKey', key)), key);
  assert.throws(() => encode('i64', Number(key.message_id)));
  assert.throws(() => encode('i64', 1n << 63n));
  assert.throws(() => encode('u64', -1n));
});

test('byte strings enforce canonical padding, lengths, UTF-8 and limits', () => {
  for (const size of [0, 1, 3, 4, 253, 254, 256, 65537]) {
    const bytes = new Uint8Array(size).fill(74);
    const encoded = encode('bytes', bytes);
    assert.equal(encoded.length % 4, 0);
    assert.deepEqual(decode('bytes', encoded), bytes);
  }
  assert.throws(() => decode('bytes', Uint8Array.of(1, 65, 0, 1)));
  assert.throws(() => decode('bytes', Uint8Array.of(254, 0, 0, 0)));
  assert.throws(() => decode('string', Uint8Array.of(1, 255, 0, 0)));
  assert.throws(() => encode('bytes', new Uint8Array(limit)));
});

test('booleans, optional fields and varuints round trip with the current schema', () => {
  for (const value of [true, false]) assert.equal(decode('bool', encode('bool', value)), value);
  assert.throws(() => decode('bool', new Uint8Array(4)));
  for (const item of [{}, { page: { cursor: Uint8Array.of(5), limit: 65537 } }]) {
    const snapshot = { snapshot_id: new Uint8Array(16), ...item };
    const wire = encode('SnapshotPage', snapshot);
    assert.deepEqual(decode('SnapshotPage', wire), snapshot);
    wire[4] |= 2;
    assert.throws(() => decode('SnapshotPage', wire));
  }
});
