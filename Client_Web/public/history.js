import { publicKey, transferGrant, UnreadableHistoryMessage, verificationCode } from './encryption.js';
import { uuid } from './rpc.js';

export const platforms = ['', 'Android', 'Windows CLI', 'Windows 桌面版', 'Linux CLI', 'Linux 桌面版', '网页版'];
const same = (a, b) => a instanceof Uint8Array && a.length === b?.length && a.every((v, i) => v === b[i]);
const enrolled = (message, key) => message.body.sealed.keys.some(k => same(k.public_key, key));
const index = key => key.conversation_id + '/' + key.message_id;
const web = 6;

function requireBinding(ok) {
  if (!ok) throw Error('设备或同步请求已变化，请重新核对两台设备');
}

export function hex(bytes) {
  return Array.from(bytes, n => n.toString(16).padStart(2, '0')).join('');
}

function grantMap(keys, grants) {
  const expected = new Set(keys.map(index));
  const found = new Map();
  for (const grant of grants) {
    const id = index(grant.key);
    requireBinding(expected.has(id) && !found.has(id));
    found.set(id, grant);
  }
  return found;
}

// Request grants only for missing recipients. Never change the server's original envelope.
export async function grantsFor(secret, messages, call) {
  const local = await publicKey(secret);
  const missing = messages.filter(m => m.key && m.body?.sealed && !m.body.sealed.file_id.length && !enrolled(m, local));
  const rows = new Map();
  for (let start = 0; start < missing.length; start += 128) {
    const batch = missing.slice(start, start + 128);
    const keys = batch.map(m => m.key);
    const { grants } = await call('history_grants', { keys });
    const found = grantMap(keys, grants);
    for (const message of batch) rows.set(message, found.get(index(message.key)));
  }
  return rows;
}

export async function readCenter(credentials, { center }) {
  const local = await publicKey(credentials.secret);
  const uid = credentials.session.account.profile.user_id;
  const devices = new Map();
  requireBinding(center?.devices?.length <= web && center?.tickets?.length <= 48);
  for (const row of center.devices) {
    requireBinding(platforms[row.platform] && !devices.has(row.platform) && row.public_key?.length === 32 &&
      row.public_key.some(Boolean) && row.login_ms > 0n && (row.platform === web) === same(row.public_key, local) &&
      ![...devices.values()].some(key => same(key, row.public_key)));
    devices.set(row.platform, row.public_key);
  }
  requireBinding(devices.has(web));
  const tickets = await Promise.all(center.tickets.map(async t => {
    const incoming = t.source === web;
    requireBinding(t.source !== t.target && platforms[t.source] && platforms[t.target] &&
      t.count >= 0n && t.ticket?.length === 16 && t.source_key?.length === 32 && t.target_key?.length === 32 &&
      (incoming || t.target === web) && same(incoming ? t.source_key : t.target_key, local) &&
      t.state >= 1 && t.state <= 5);
    const active = t.state <= 2 && same(devices.get(t.source), t.source_key) && same(devices.get(t.target), t.target_key);
    const code = active ? await verificationCode(uid, t) : '';
    return { ...t, incoming, code, state: !active && t.state <= 2 ? 5 : t.state,
      peer: incoming ? t.target : t.source, id: hex(t.ticket) };
  }));
  return { devices: center.devices, tickets };
}

export async function requestHistory(credentials, call, source) {
  const ticket = uuid();
  const next = await readCenter(credentials, await call('request_history', { source_key: source.public_key, ticket }));
  const row = next.tickets.find(t => same(t.ticket, ticket));
  requireBinding(row && !row.incoming && row.peer === source.platform && same(row.source_key, source.public_key));
  return next;
}

function bound(center, confirmed) {
  const next = center.tickets.find(t => t.id === confirmed.id);
  requireBinding(next && next.incoming === confirmed.incoming && next.source === confirmed.source && next.target === confirmed.target &&
    same(next.source_key, confirmed.source_key) && same(next.target_key, confirmed.target_key));
  return next;
}

// Only a local user action can start this loop. Reconnecting or observing a remote
// "transferring" state alone must never trigger a new export from the browser.
export async function reviewHistory(credentials, call, confirmed, approve, progress, signal) {
  const uid = credentials.session.account.profile.user_id;
  const { ticket, code } = confirmed;
  let center = await readCenter(credentials, await call('security_center'));
  let t = bound(center, confirmed);
  requireBinding(code && t.code === code && t.state === confirmed.state);
  if (!approve) return readCenter(credentials, await call('review_history', { ticket, approve }));
  requireBinding(t.incoming);
  if (t.state === 1) {
    center = await readCenter(credentials, await call('review_history', { ticket, approve }));
    t = bound(center, confirmed);
  }
  requireBinding(approve && t.state === 2 && t.code === code);
  let previous;
  while (t.state === 2) {
    requireBinding(t.code === code);
    progress(center);
    if (signal?.aborted) break;
    const batch = await call('history_batch', { ticket });
    requireBinding(batch.cursor >= 0n && (previous === undefined || batch.cursor > previous) &&
      batch.messages.length <= 64 && batch.grants.length <= 64);
    previous = batch.cursor;
    const prior = grantMap(batch.messages.map(m => m.key), batch.grants);
    const grants = [];
    for (const message of batch.messages) {
      if (signal?.aborted) break;
      if (!message.body?.sealed || enrolled(message, t.target_key)) continue;
      const received = prior.get(index(message.key));
      if (!enrolled(message, t.source_key) && !received) continue;
      // One corrupted or unreadable message must not block later valid history.
      try {
        grants.push(await transferGrant(credentials.secret, uid, t, message, received));
      } catch (error) {
        if (!(error instanceof UnreadableHistoryMessage)) throw error;
      }
    }
    // Stop before publishing the current batch. Already shared history is irreversible.
    if (signal?.aborted) break;
    center = await readCenter(credentials, await call('submit_history', { ticket, cursor: batch.cursor, grants }));
    t = bound(center, confirmed);
  }
  if (t.state === 2 && signal?.aborted) {
    return readCenter(credentials, await call('review_history', { ticket, approve: false }));
  }
  requireBinding(t.state === 3);
  return center;
}
