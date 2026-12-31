import { encode, decode } from './wire.js';
import { scoped, unwrap, wrap } from './session.js';
import { hex } from './history.js';
import { roomId } from './messages.js';

const limit = 64;
const range = prefix => IDBKeyRange.bound(prefix, prefix + '\uffff');
const keyOf = key => key.conversation_id + '/' + key.message_id;
async function operation(room, uuid) {
  const key = new TextEncoder().encode(room + '/' + hex(uuid));
  return 'out/' + hex(new Uint8Array(await crypto.subtle.digest('SHA-256', key)));
}
const valid = ok => { if (!ok) throw Error('消息同步数据不完整'); };
const put = (table, record) => table.put(record, record.id);
const read = (owner, signal, action) => scoped(owner, signal, 'readonly', action);
const write = (owner, signal, action) => scoped(owner, signal, 'readwrite', action);

function participant(me, room) {
  const high = Number(room >> 32n);
  const low = Number(room & 0xffffffffn);
  valid(low > 0 && high > low && high <= 0x7fffffff && (me === low || me === high));
  return high === me ? low : high;
}

export function validatePage(me, after, page) {
  valid(page.events.length <= limit && (!page.has_more || page.events.length));
  let seq = after;
  for (const event of page.events) {
    valid(event.sync_seq === ++seq);
    if (event.message) {
      const m = event.message;
      valid(m.key?.message_id > 0n && m.created_at > 0n && m.client_message_id?.length === 16);
      const peer = participant(me, m.key.conversation_id);
      valid(m.sender_id === me || m.sender_id === peer);
      valid(m.body && (peer === 1 || m.body.sealed || m.body.call));
      valid(m.sender_id === me ? !m.my_receipt : !m.author_summary && m.my_receipt?.user_id === me && !m.my_receipt.key);
    } else if (event.receipt) {
      const r = event.receipt.receipt;
      valid(r?.key?.message_id > 0n && r.delivered_at > 0n && (!r.read_at || r.read_at >= r.delivered_at));
      const peer = participant(me, r.key.conversation_id);
      valid(r.user_id === me ? !event.receipt.author_summary : r.user_id === peer);
    } else if (event.deleted) {
      participant(me, event.deleted.conversation_id);
      valid(event.deleted.message_ids.length && event.deleted.message_ids.every(id => id > 0n));
    } else valid(event.suppressed);
  }
  valid(page.through_seq === seq);
}

async function changes(data, event) {
  const me = data.session.account.profile.user_id;
  if (event.message) {
    const m = event.message;
    const key = keyOf(m.key);
    const record = await wrap(data, 'message/' + key, encode('ChatMessage', m));
    return { key, record, echo: me === m.sender_id && await operation(m.key.conversation_id, m.client_message_id) };
  }
  if (event.receipt) {
    const key = keyOf(event.receipt.receipt.key);
    return { key, record: await wrap(data, 'receipt/' + key, encode('ReceiptChanged', event.receipt)) };
  }
  if (event.deleted) {
    const room = event.deleted.conversation_id;
    return { deleted: event.deleted.message_ids.map(id => room + '/' + id) };
  }
  return {};
}

export function sendResult(request, response, query) {
  const { state, client_message_id: id, created_at: time, key, failure } = response;
  valid(hex(id) === hex(request.client_message_id));
  valid(state >= 1 && state <= (query ? 4 : 3) && (state === 3 ? failure > 0 : failure === 0));
  if (state === 2) {
    valid(key?.conversation_id === request.conversation_id && key.message_id > 0n && time > 0n);
    return { stage: 'sent', official: keyOf(key), time: Number(time) };
  }
  valid(!key && time === 0n);
  return { stage: ['', 'accepted', '', 'failed', 'missing'][state], failure };
}

async function serialize(data, item) {
  const { id, wire, ...metadata } = item;
  const bytes = new TextEncoder().encode(JSON.stringify({ ...metadata, wire: Array.from(wire) }));
  return wrap(data, id, bytes);
}

async function restore(data, record) {
  const bytes = await unwrap(data, record);
  try {
    const item = JSON.parse(new TextDecoder().decode(bytes));
    item.wire = Uint8Array.from(item.wire);
    const request = decode('SendMessageRequest', item.wire);
    valid(request.allow_pending && request.body?.sealed && item.peer > 1);
    valid(roomId(data.session.account.profile.user_id, item.peer) === request.conversation_id);
    valid(await operation(request.conversation_id, request.client_message_id) === record.id);
    return { ...item, id: record.id };
  } finally { bytes.fill(0); }
}

// One instance per authenticated connection. A closed socket aborts outstanding database
// transactions, including those still waiting for the current owner check.
export class Delivery {
  #data;
  #call;
  #signal;
  #me;
  #cursor;
  #deleted;
  #fresh = new Set();

  constructor(data, signal, call) {
    this.#data = data;
    this.#signal = signal;
    this.#call = call;
    this.#me = data.session.account.profile.user_id;
  }

  deleted(room, id) {
    return this.#deleted?.has(room + '/' + id);
  }

  async catchUp() {
    const data = this.#data;
    const signal = this.#signal;
    if (!this.#deleted) {
      const keys = await read(data, signal, table => table.getAllKeys(range('gone/')));
      this.#deleted = new Set(keys.map(id => id.slice(5)));
      this.#cursor = (await read(data, signal, table => table.get('cursor'))) ?? 0n;
    }
    let changed = false;
    for (;;) {
      const after = this.#cursor;
      const page = await this.#call('get_updates', { after_seq: after, limit });
      validatePage(this.#me, after, page);
      if (!page.events.length) return changed;
      const entries = await Promise.all(page.events.map(event => changes(data, event)));
      const removed = new Set(entries.flatMap(entry => entry.deleted || []));
      await write(data, signal, (table, guard) => {
        const cursor = table.get('cursor');
        cursor.onsuccess = guard(() => {
          valid((cursor.result ?? 0n) === after);
          for (const { key, record, echo } of entries) {
            if (record && !removed.has(key) && !this.#deleted.has(key)) put(table, record);
            if (echo) table.delete(echo);
          }
          for (const id of removed) {
            table.delete('message/' + id);
            table.delete('receipt/' + id);
            table.put(true, 'gone/' + id);
          }
          table.put(page.through_seq, 'cursor');
        });
      });
      for (const id of removed) this.#deleted.add(id);
      this.#cursor = page.through_seq;
      changed = true;
      if (!page.has_more) return changed;
    }
  }

  async enqueue(item, request, replaced) {
    const id = await operation(request.conversation_id, request.client_message_id);
    const wire = encode('SendMessageRequest', { ...request, allow_pending: true });
    const row = await serialize(this.#data, { ...item, id, wire });
    await write(this.#data, this.#signal, table => {
      table.add(row, id);
      if (replaced) table.delete(replaced);
    });
    this.#fresh.add(id);
    return id;
  }

  async #resolve(item) {
    const request = decode('SendMessageRequest', item.wire);
    const { client_message_id, conversation_id } = request;
    if (!this.#fresh.delete(item.id)) {
      const response = await this.#call('get_send_status', { conversation_id, client_message_id });
      const result = sendResult(request, response.result, true);
      if (result.stage !== 'missing') return result;
    }
    // Replay the exact saved envelope. Only an explicit rejection permits a new operation.
    try {
      return sendResult(request, await this.#call('send_message', request), false);
    } catch (error) {
      if (![1, 103, 104, 105, 200, 300].includes(error.code)) throw error;
      return { stage: 'failed', failure: error.code };
    }
  }

  async drain() {
    const data = this.#data;
    const signal = this.#signal;
    const rows = await read(data, signal, table => table.getAll(range('out/')));
    const items = await Promise.all(rows.map(row => restore(data, row)));
    const blocked = new Set();
    const pending = [];
    for (const item of items.sort((a, b) => a.time - b.time)) {
      if (!blocked.has(item.peer) && ['sending', 'accepted'].includes(item.stage)) {
        try {
          const result = await this.#resolve(item);
          if (result.stage !== item.stage) {
            Object.assign(item, result);
            const saved = await serialize(data, item);
            await write(data, signal, table => put(table, saved));
          }
        } catch (error) {
          if (![5, 6, 7].includes(error.code)) throw error;
          blocked.add(item.peer);
        }
      }
      if (item.official && this.#deleted.has(item.official)) {
        await write(data, signal, table => table.delete(item.id));
        continue;
      }
      const { wire, ...display } = item;
      pending.push(display);
    }
    return pending;
  }
}
