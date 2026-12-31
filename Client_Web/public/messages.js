import { open, seal } from './encryption.js';
import { encode, decode } from './wire.js';
import { uuid } from './rpc.js';
import { grantsFor, hex } from './history.js';

export function roomId(me, peer) {
  if (peer < 0) return BigInt(-peer);
  return (BigInt(Math.max(me, peer)) << 32n) | BigInt(Math.min(me, peer));
}

function summary(body) {
  if (body.text) return body.text.text;
  if (body.call) return '［通话记录］';
  if (body.image) return '［图片］';
  if (body.audio) return '［语音］';
  if (body.file) return '［附件］';
  if (body.system) return ['', '群聊已创建', '新成员加入了群聊', '成员已退出群聊', '群聊已解散'][body.system.action] || '群通知';
  return '［暂不支持的消息］';
}

export async function display(credentials, peer, m, names = new Map(), grant) {
  const me = credentials.session.account.profile.user_id;
  const room = roomId(me, peer);
  const own = m.sender_id === me;
  if (m.key?.conversation_id !== room || m.key.message_id <= 0n ||
      (peer > 0 && !own && m.sender_id !== peer)) throw Error('消息与会话不匹配');
  const row = {
    id: String(m.key.message_id), own, sender: names.get(m.sender_id) || '#' + m.sender_id,
    operation: own ? hex(m.client_message_id) : undefined,
    time: Number(m.created_at), read: own ? m.author_summary?.read > 0 : !!m.my_receipt?.read_at
  };
  const body = m.body || {};
  if (peer <= 1 || body.call) return { ...row, text: summary(body) };
  if (body.sealed?.file_id.length) return { ...row, text: '［加密附件，请用其他客户端查看］' };
  try {
    if (!body.sealed) throw Error();
    const plain = await open(credentials.secret, {
      room, id: m.key.message_id, author: m.sender_id, operation: m.client_message_id
    }, body.sealed, grant);
    try {
      const inner = decode('MessageBody', plain);
      if (!inner.text || inner.text.mentions.length) throw Error();
      return { ...row, text: inner.text.text };
    } finally {
      plain.fill(0);
    }
  } catch (error) {
    const missing = error.code === 'MISSING_KEY';
    return { ...row, text: missing ? '此设备没有这条消息的密钥' : '消息未通过加密验证', unavailable: true, missing };
  }
}

export async function prepare(credentials, peer, text, request, operation = uuid()) {
  if (!text.trim() || /[\u0000-\u0008\u000B-\u001F\u007F]/u.test(text) ||
      new TextEncoder().encode(text).length > 4096) throw Error('请输入有效文字，最多 4096 个 UTF-8 字节');
  const author = credentials.session.account.profile.user_id;
  const room = roomId(author, peer);
  const message = { text: { text, mentions: [] } };
  const payload = { conversation_id: room, client_message_id: operation, body: message };
  if (peer > 1) {
    const { devices } = await request('get_device_keys', { peer_id: peer });
    if (!devices.some(d => d.user_id === peer)) throw Error('对方还没有可接收加密消息的设备');
    const plain = encode('MessageBody', message);
    try {
      payload.body = { sealed: await seal(credentials.secret, { room, author, operation }, devices, plain) };
    } finally {
      plain.fill(0);
    }
  }
  return payload;
}

export async function pages(request, method, list, limit, fields = {}) {
  let cursor = new Uint8Array();
  const all = [];
  for (let n = 0; n < 128; ++n) {
    const page = { limit, cursor };
    const args = method === 'list_members' ? { page } : { pagination: { page } };
    const result = await request(method, { ...args, ...fields });
    all.push(...result[list]);
    if (!result.page?.has_more) return all;
    cursor = result.page.next_cursor;
    if (!cursor?.length) break;
  }
  throw Error('服务器返回的列表不完整');
}

export async function listDialogs(credentials, request, previous) {
  const [contacts, groups, conversations] = await Promise.all([
    pages(request, 'list_contacts', 'contacts', 128, { watch_changes: true }),
    pages(request, 'list_groups', 'groups', 64, { watch_changes: true }),
    pages(request, 'list_conversations', 'conversations', 129)
  ]);
  const inbox = new Map(conversations.map(c => [c.user_id, c]));
  const grants = await grantsFor(credentials.secret, conversations.map(c => c.last_message).filter(Boolean), request);
  const dialogs = [];
  for (const contact of contacts) {
    if (!contact.peer || contact.state !== 2) continue;
    const peer = contact.peer.user_id;
    const row = inbox.get(peer);
    const latest = row?.last_message && await display(credentials, peer, row.last_message, undefined, grants.get(row.last_message));
    dialogs.push({
      peer, name: contact.remark || contact.peer.nickname, kind: peer === 1 ? 'bot' : 'private',
      preview: latest?.text ?? '', time: latest?.time ?? 0, unread: Number(row?.unread_count || 0), missing: latest?.missing
    });
  }
  for (const group of groups) {
    if (group.dissolved) continue;
    const peer = -group.group_id;
    const prior = previous.find(item => item.peer === peer);
    dialogs.push({ peer, name: group.name, kind: 'group', preview: prior?.preview ?? '',
      time: prior?.time ?? 0, unread: group.unread_count });
  }
  return { dialogs: dialogs.sort((a, b) => b.time - a.time || a.name.localeCompare(b.name, 'zh-CN')), contacts, groups };
}

export async function listApplications(me, contacts, groups, request) {
  const items = [];
  for (const c of contacts) {
    if (c.state !== 1 || !c.peer || c.peer.user_id === me || c.application_id <= 0n) continue;
    const incoming = c.target_id === me;
    if (incoming ? c.applicant_id !== c.peer.user_id : c.target_id !== c.peer.user_id || c.applicant_id !== me) continue;
    items.push({ id: 'friend/' + c.application_id, category: 'friends', peer: c.peer.user_id,
      name: c.peer.nickname, incoming, time: Number(c.updated_at), application: c.application_id });
  }
  for (const g of groups) {
    if (g.dissolved || g.owner_id !== me || !g.pending_count) continue;
    const applicants = await pages(request, 'list_join_applications', 'applications', 128, { group_id: g.group_id });
    for (const a of applicants) {
      if (a.group_id !== g.group_id || a.state !== 1 || !a.applicant || a.application_id <= 0n) continue;
      items.push({ id: 'group/' + g.group_id + '/' + a.application_id, category: 'groups', peer: a.applicant.user_id,
        name: a.applicant.nickname, group: g.group_id, title: g.name, incoming: true,
        time: Number(a.updated_at), application: a.application_id });
    }
  }
  return items.sort((a, b) => b.time - a.time);
}

export async function decideApplication(item, accept, call) {
  const args = { operation_id: uuid(), application_id: item.application, accept };
  const result = item.group ? (await call('decide_join', { ...args, group_id: item.group })).application
    : (await call('decide_contact', args)).contact;
  if (result?.application_id !== item.application || result.state !== (accept ? 2 : 3) ||
      (item.group ? result.group_id !== item.group : result.applicant_id !== item.peer)) {
    throw Error('申请状态已变化，请刷新后再试');
  }
}
