import { RippleClient } from './client.js';
import { notificationCenter } from './notifications.js';

const $ = selector => document.querySelector(selector);
const mobile = matchMedia('(max-width: 740px)');
const dark = matchMedia('(prefers-color-scheme: dark)');
const sysTime = new Intl.DateTimeFormat('zh-CN', { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' });
const sysDay = new Intl.DateTimeFormat('zh-CN', { month: 'long', day: 'numeric' });
const client = new RippleClient(render);
const drafts = new Map();
const sends = new Set();
const composer = $('#composer');
const scroller = $('#scroll');
const workspace = $('#workspace');
const query = $('#within');
const account = $('#account');
const logoutWarning = $('#confirmation p').textContent;
let state = { status: 'starting', me: null, peer: 0, dialogs: [], messages: [] };
let filter = 'all';
let selection = 0;
let loggingIn = false;
let noticeTimer;
let searchIndex = 0;
let matching = [];
let accountGeneration = 0;
let preference;
let previousMessages = [];
let readFrame = 0;
const center = notificationCenter({ client, element, icon, avatar, select, scheduleRead, showNotice });

function scheduleRead() {
  if (readFrame) return;
  readFrame = requestAnimationFrame(() => {
    readFrame = 0;
    // Sample the active DOM at paint time. A room change may have replaced every row.
    if (!state.peer || !state.me || state.status !== 'online' || account.open || center.open ||
        !document.hasFocus() || document.visibilityState !== 'visible') return;
    const viewport = scroller.getBoundingClientRect();
    if (viewport.height <= 0 || viewport.width <= 0) return;
    const ids = [];
    for (const node of $('#messages').querySelectorAll('.message:not(.own)')) {
      const rect = node.getBoundingClientRect();
      const overlap = Math.min(rect.bottom, viewport.bottom) - Math.max(rect.top, viewport.top);
      if (overlap > 0 && overlap >= Math.min(rect.height, viewport.height) / 2) ids.push(node.dataset.message);
    }
    if (ids.length) client.markRead(ids);
  });
}

window.addEventListener('focus', scheduleRead);
window.addEventListener('resize', scheduleRead);
document.addEventListener('visibilitychange', scheduleRead);
account.addEventListener('close', scheduleRead);
new ResizeObserver(scheduleRead).observe(scroller);

// Use text nodes for all peer data, including names, quotes and emoji.
function element(tag, className, content) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (content !== undefined) node.textContent = content;
  return node;
}

function icon(name) {
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg');
  const use = document.createElementNS(svg.namespaceURI, 'use');
  svg.setAttribute('aria-hidden', 'true');
  use.setAttribute('href', '#' + name);
  svg.append(use);
  return svg;
}

function avatar(person) {
  const id = person.peer ?? person.id;
  const face = element('span', 'avatar tone-' + (Math.abs(id) % 6));
  face.setAttribute('aria-hidden', 'true');
  if (person.kind === 'bot') {
    const img = document.createElement('img');
    img.src = './ripple.svg';
    img.alt = '';
    face.append(img);
  } else if (person.kind === 'group') {
    face.append(icon('group'));
  } else {
    face.textContent = [...person.name.trim()][0]?.toLocaleUpperCase() || '#';
  }
  return face;
}

function setTheme() {
  const night = preference ? preference === 'dark' : dark.matches;
  document.documentElement.dataset.theme = night ? 'dark' : 'light';
  for (const toggle of document.querySelectorAll('.theme')) {
    toggle.setAttribute('aria-label', night ? '切换浅色主题' : '切换深色主题');
    toggle.replaceChildren(icon(night ? 'sun' : 'moon'));
  }
}

try {
  preference = localStorage.getItem('ripple.theme');
} catch {
  // The browser may forbid persistent storage for this origin.
}
setTheme();
dark.addEventListener('change', setTheme);
for (const toggle of document.querySelectorAll('.theme')) {
  toggle.onclick = () => {
    preference = document.documentElement.dataset.theme === 'light' ? 'dark' : 'light';
    setTheme();
    try { localStorage.setItem('ripple.theme', preference); } catch { /* Keep the in-memory setting. */ }
  };
}

function setActivity(container, activity) {
  const label = activity?.replace(/[. …]+$/u, '') || '';
  if (container.textContent === label) return;
  container.textContent = label;
  if (!label) return;
  const dots = element('span', 'dots');
  dots.setAttribute('aria-hidden', 'true');
  dots.append(element('i'), element('i'), element('i'));
  container.append(dots);
}

function dateLabel(ms) {
  const date = new Date(ms);
  const today = new Date();
  if (date.toDateString() === today.toDateString()) return '今天';
  today.setDate(today.getDate() - 1);
  if (date.toDateString() === today.toDateString()) return '昨天';
  const year = date.getFullYear();
  return (year === new Date().getFullYear() ? '' : year + '年') + sysDay.format(date);
}

function previewTime(ms) {
  if (!ms) return '';
  const day = dateLabel(ms);
  return day === '今天' ? sysTime.format(ms) : day;
}

function info(room) {
  switch (room.kind) {
    case 'group': return '群聊 · #' + Math.abs(room.peer);
    case 'bot': return '机器人 · 非端到端加密';
    default: return '端到端加密 · #' + room.peer;
  }
}

function showNotice(message, reconnect = false) {
  clearTimeout(noticeTimer);
  $('#notice').hidden = !message;
  $('#notice span').textContent = message || '';
  $('#retry').hidden = !reconnect;
  $('#clear').hidden = reconnect;
  if (message && !reconnect) {
    noticeTimer = setTimeout(() => showNotice(connectionMessage(), true), 4600);
  }
}

function connectionMessage() {
  if (!state.me || state.status === 'online') return '';
  return state.status === 'offline' ? '连接已断开' : '正在重新连接…';
}

function report(error) {
  const message = error?.message || '操作失败，请稍后重试。';
  if (state.me) {
    showNotice(message, state.status === 'offline');
  } else {
    $('#login-error').textContent = message;
  }
}

function setFilter(value) {
  filter = value;
  for (const button of document.querySelectorAll('#filters button')) {
    button.setAttribute('aria-pressed', String(filter === button.dataset.filter));
  }
  renderDialogs();
}

function renderDialogs() {
  const list = $('#dialogs');
  const needle = $('#search').value.trim().toLocaleLowerCase();
  const active = document.activeElement;
  const existing = new Map([...list.children].map(node => [node.dataset.peer, node]));
  const result = state.dialogs.filter(room => {
    if (filter === 'unread' && !room.unread) return false;
    if (filter === 'people' && room.kind === 'group') return false;
    if (filter === 'group' && room.kind !== 'group') return false;
    return !needle || room.name.toLocaleLowerCase().includes(needle) || String(Math.abs(room.peer)).includes(needle);
  });

  if (!result.length) {
    const empty = element('div', 'no-result');
    empty.append(icon(needle ? 'lens' : 'chat'), element('p', '', needle ? '没有匹配的会话' :
      filter === 'unread' ? '暂无未读消息' : filter === 'group' ? '还没有加入群聊' : '暂无会话'));
    list.replaceChildren(empty);
    return;
  }
  const ordered = [];
  for (const room of result) {
    const key = String(room.peer);
    const row = existing.get(key) || element('button', 'dialog');
    if (!row.dataset.peer) {
      row.dataset.peer = key;
      row.onclick = () => select(room.peer);
      row.append(avatar(room), element('strong'), element('time'), element('span', 'preview'), element('span', 'badge'));
    }
    row.setAttribute('aria-current', String(state.peer === room.peer));
    if (row.children[1].textContent !== room.name) {
      row.firstChild.replaceWith(avatar(room));
      row.children[1].textContent = room.name;
    }
    row.querySelector('time').textContent = previewTime(room.time);
    const preview = row.querySelector('.preview');
    const draft = room.peer !== state.peer && drafts.get(room.peer);
    preview.classList.toggle('live', !!room.activity);
    preview.classList.toggle('draft', !!draft && !room.activity);
    if (room.activity) {
      setActivity(preview, room.activity);
    } else {
      preview.textContent = draft ? '草稿 · ' + draft : room.preview || info(room);
    }
    const badge = row.querySelector('.badge');
    badge.hidden = !room.unread;
    badge.textContent = room.unread > 99 ? '99+' : String(room.unread || '');
    ordered.push(row);
    existing.delete(key);
  }
  for (const row of existing.values()) row.remove();
  ordered.forEach((row, index) => {
    if (list.children[index] !== row) list.insertBefore(row, list.children[index] || null);
  });
  if (ordered.includes(active)) active.focus({ preventScroll: true });
}

async function select(peer) {
  if (state.peer === peer) return;
  const token = ++selection;
  const previous = $('#dialogs [aria-current="true"]');
  stopTyping();
  try {
    // Focus the newly selected room without waiting for its history round trip.
    const loading = client.select(peer);
    if (peer && !mobile.matches) composer.focus();
    if (!peer) (previous?.isConnected ? previous : $('#profile')).focus({ preventScroll: true });
    await loading;
  } catch (error) {
    if (token === selection) report(error);
  }
}

function renderThread(room, changed) {
  workspace.classList.toggle('in-chat', Boolean(room));
  if (changed) {
    closeLookup();
    setEmoji(false);
    composer.value = drafts.get(state.peer) || '';
    previousMessages = [];
    $('#messages').replaceChildren();
    $('#latest').hidden = true;
  }
  if (!room) {
    $('#thread-title').textContent = '';
    $('#face').replaceChildren();
    setActivity($('#activity'), '');
    return;
  }
  if (changed || $('#thread-title').textContent !== room.name) {
    $('#face').replaceChildren(avatar(room));
    $('#thread-title').textContent = room.name;
    $('#subtitle').replaceChildren(info(room));
    if (room.kind === 'private') $('#subtitle').prepend(icon('lock'));
  }
  const activity = state.status === 'online' ? room.activity : '';
  $('#subtitle').hidden = !!activity;
  setActivity($('#activity'), activity);
  updateSend();
  renderMessages(room, changed);
  scheduleRead();
}

function messageNode(message, group) {
  const row = element('div', message.own ? 'message own' : 'message');
  row.dataset.message = String(message.id);
  const bubble = element('div', 'bubble');
  if (group && !message.own) bubble.append(element('strong', 'author', message.sender));
  const body = element('span', 'body', message.text);
  body.dir = 'auto';
  const meta = element('span', 'meta', sysTime.format(message.time));
  if (message.stage === 'failed') {
    const retry = element('button', 'retry-send', '发送失败 · 重试');
    retry.type = 'button';
    retry.onclick = () => client.retry(message.id).catch(report);
    meta.append(retry);
  } else if (message.stage === 'sending' || message.stage === 'accepted') {
    const status = element('span', 'send-stage', message.stage === 'accepted' ? '已受理' : '发送中');
    status.setAttribute('role', 'status');
    meta.append(status);
  } else if (message.own && !group) {
    const tick = icon(message.read ? 'read' : 'tick');
    tick.removeAttribute('aria-hidden');
    tick.setAttribute('role', 'img');
    tick.setAttribute('aria-label', message.read ? '已读' : '已发送');
    meta.append(tick);
  }
  bubble.append(body, meta);
  if (message.missing) {
    const restore = element('button', 'recover-message', '恢复聊天记录');
    restore.onclick = center.devices;
    bubble.append(restore);
  }
  row.append(bubble);
  return row;
}

function atBottom() {
  return scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight <= 56;
}

function scrollDown() {
  scroller.scrollTop = scroller.scrollHeight;
  $('#latest').hidden = true;
}

function renderMessages(room, changed) {
  const wasAtBottom = atBottom();
  const oldHeight = scroller.scrollHeight;
  const echoes = new Set(state.messages.filter(row => row.own).map(row => row.operation));
  const messages = [...state.messages, ...state.outbox.filter(row => row.peer === room.peer && !echoes.has(row.operation))];
  $('#older').hidden = !state.hasMore;
  $('#older').disabled = state.loading;
  $('#older').textContent = state.loading ? '加载中…' : '加载更早的消息';
  $('#empty').hidden = !!messages.length;
  $('#empty p').textContent = state.loading ? '正在加载…' : room.kind === 'bot'
    ? '向 Ripple Bot 发送一条消息开始对话' : '还没有消息，打个招呼吧';
  if (!changed && messages.length === previousMessages.length && messages.every((m, i) => {
    const last = previousMessages[i];
    return m.id === last.id && m.text === last.text && m.missing === last.missing && m.read === last.read &&
      m.stage === last.stage && m.sender === last.sender;
  })) return;

  const stream = $('#messages');
  const first = previousMessages[0];
  const anchor = first && stream.querySelector('[data-message]')?.getBoundingClientRect().top;
  const oldTail = previousMessages.at(-1);
  const priorMissing = new Set(previousMessages.filter(m => m.missing).map(m => m.id));
  const tail = messages.at(-1);
  const nodes = [];
  let day;
  for (const message of messages) {
    const nextDay = dateLabel(message.time);
    if (nextDay !== day) {
      day = nextDay;
      nodes.push(element('time', 'day', day));
    }
    const node = messageNode(message, room.kind === 'group');
    if (priorMissing.has(message.id) && !message.unavailable) node.classList.add('restored');
    nodes.push(node);
  }
  previousMessages = messages.map(m => ({ ...m }));
  stream.replaceChildren(...nodes);
  if (!changed && first && messages[0]?.id !== first.id && messages.some(m => m.id === first.id)) {
    const marker = nodes.find(node => node.dataset.message === String(first.id));
    scroller.scrollTop += marker && anchor !== undefined
      ? marker.getBoundingClientRect().top - anchor : scroller.scrollHeight - oldHeight;
  } else if (changed || wasAtBottom || (tail?.own && tail.id !== oldTail?.id)) {
    scrollDown();
  }
  if (!$('#lookup').hidden) highlight(false);
}

function resetAccount() {
  ++accountGeneration;
  ++selection;
  account.close();
  center.reset();
  sends.clear();
  drafts.clear();
  previousMessages = [];
  $('#profile').replaceChildren();
  $('#dialogs').replaceChildren();
  $('#messages').replaceChildren();
  $('#thread-title').textContent = '';
  $('#subtitle').replaceChildren();
  $('#activity').replaceChildren();
  $('#face').replaceChildren();
  $('#account-name').textContent = '';
  $('#account-face').replaceChildren();
  $('#account-meta').textContent = '';
  $('#search').value = '';
  $('#email').value = '';
  $('#login-error').textContent = '';
  $('#password').value = '';
  if ($('#password').type === 'text') $('#reveal').click();
  composer.value = '';
  workspace.classList.remove('in-chat');
  filter = 'all';
  setEmoji(false);
  closeLookup();
  showNotice('');
}

function render(next) {
  const previous = state;
  state = { ...next };
  const signedIn = !!state.me;
  $('#entrance').hidden = signedIn;
  workspace.hidden = !signedIn;
  const switched = previous.me?.id !== state.me?.id;
  if (switched) resetAccount();
  if (!signedIn) {
    updateLogin();
    if (state.error) report(new Error(state.error));
    return;
  }
  if (switched || state.status !== previous.status) {
    $('#confirmation p').textContent = logoutWarning + (state.status === 'online' ? '' :
      '当前未连接，仅能在本机退出，网页版可能仍占用一个登录名额。');
  }
  if (switched || previous.me?.name !== state.me.name) {
    $('#profile').replaceChildren(avatar(state.me));
    $('#account-face').replaceChildren(avatar(state.me));
    $('#account-name').textContent = state.me.name;
    $('#account-meta').textContent = state.me.email + ' · #' + state.me.id;
    setFilter('all');
  }
  if (next.error && next.error !== previous.error) {
    report(new Error(next.error));
  } else if (switched || state.status !== previous.status) {
    showNotice(connectionMessage(), true);
  }
  renderDialogs();
  center.update(state);
  const room = state.dialogs.find(item => item.peer === state.peer);
  renderThread(room, switched || previous.peer !== state.peer);
}

function updateLogin() {
  const clearing = state.status === 'clearing';
  const retryClear = state.status === 'clearFailed';
  const busy = loggingIn || clearing || state.status === 'starting' || state.status === 'connecting';
  for (const field of [$('#email'), $('#password'), $('#reveal')]) {
    field.disabled = clearing || retryClear;
  }
  $('#login').disabled = busy;
  $('#login span').textContent = clearing ? '正在清除登录信息' : retryClear ? '重试清除' :
    loggingIn ? '正在登录' : busy ? '正在连接' : '登录';
  $('#login').classList.toggle('busy', busy);
}

$('#credentials').onsubmit = async event => {
  event.preventDefault();
  if ($('#login').disabled) return;
  $('#login-error').textContent = '';
  if (state.status === 'clearFailed') {
    await client.logout().catch(report);
    return;
  }
  loggingIn = true;
  updateLogin();
  try {
    await client.login($('#email').value.trim(), $('#password').value);
  } catch (error) {
    report(error);
  } finally {
    loggingIn = false;
    updateLogin();
  }
};
$('#credentials').oninput = () => { $('#login-error').textContent = ''; };
$('#reveal').onclick = () => {
  const reveal = $('#password').type === 'password';
  $('#password').type = reveal ? 'text' : 'password';
  $('#reveal').setAttribute('aria-label', reveal ? '隐藏密码' : '显示密码');
  $('#reveal').replaceChildren(icon(reveal ? 'hidden-eye' : 'eye'));
};
$('#profile').onclick = () => {
  $('#security').hidden = false;
  $('#confirmation').hidden = true;
  $('#logout').hidden = false;
  account.showModal();
};
$('#logout').onclick = () => {
  $('#security').hidden = true;
  $('#confirmation').hidden = false;
  $('#logout').hidden = true;
  $('#cancel').focus();
};
$('#cancel').onclick = () => account.close();
$('#confirm-logout').onclick = async () => {
  $('#confirm-logout').disabled = true;
  try {
    await client.logout();
  } catch (error) {
    account.close();
    report(error);
  } finally {
    $('#confirm-logout').disabled = false;
  }
};
$('#retry').onclick = () => Promise.resolve(client.reconnect()).catch(report);
$('#clear').onclick = () => showNotice('');
$('#back').onclick = () => select(0);
$('#search').oninput = renderDialogs;
for (const button of document.querySelectorAll('#filters button')) {
  button.onclick = () => setFilter(button.dataset.filter);
}
$('#older').onclick = () => {
  const token = selection;
  client.loadOlder().catch(error => {
    if (token === selection) report(error);
  });
};
$('#latest').onclick = scrollDown;
scroller.onscroll = () => {
  $('#latest').hidden = atBottom();
  scheduleRead();
};

function updateSend() {
  const pending = sends.has(state.peer);
  $('#send').disabled = state.status !== 'online' || !composer.value.trim() || pending;
  $('#send').classList.toggle('busy', pending);
  $('#send').setAttribute('aria-label', pending ? '发送中' : '发送');
}

function typing(active) {
  if (state.peer <= 1) return;
  Promise.resolve(client.typing(active)).catch(() => {});
}

function stopTyping() {
  typing(false);
}

composer.oninput = () => {
  if (composer.value) drafts.set(state.peer, composer.value);
  else drafts.delete(state.peer);
  updateSend();
  typing(!!composer.value.trim() && document.hasFocus());
};
composer.onblur = stopTyping;
window.addEventListener('blur', stopTyping);
composer.onkeydown = event => {
  if (event.key === 'Enter' && !event.isComposing && event.keyCode !== 229 && !event.shiftKey) {
    event.preventDefault();
    $('#write').requestSubmit();
  }
};
$('#write').onsubmit = async event => {
  event.preventDefault();
  if ($('#send').disabled) return;
  const peer = state.peer;
  const text = composer.value;
  const generation = accountGeneration;
  sends.add(peer);
  stopTyping();
  setEmoji(false);
  updateSend();
  composer.focus();
  try {
    await client.send(text);
    if (generation !== accountGeneration) return;
    if (drafts.get(peer) === text) {
      drafts.delete(peer);
      if (peer === state.peer) composer.value = '';
      renderDialogs();
    }
    if (peer === state.peer) scrollDown();
  } catch (error) {
    if (generation === accountGeneration) report(error);
  } finally {
    if (generation === accountGeneration) {
      sends.delete(peer);
      updateSend();
    }
  }
};

function setEmoji(open) {
  $('#emoji-panel').hidden = !open;
  $('#smile').setAttribute('aria-expanded', String(open));
}

for (const symbol of '😀 😄 😆 😂 🥹 😊 😇 🙃 😉 😍 🥰 😘 😋 😜 🤪 🤔 🤫 😎 🤩 🥳 😭 😮 😅 🫠 😴 🥺 🤗 🤝 👋 👍 👏 🙏 🌊 💜 ❤️ 🫶 🎉 🔥 ✨ ⭐ 🌙 ☀️ 🌈 🌷 🐱 🐶 ☕ 🍰'.split(' ')) {
  const button = element('button', '', symbol);
  button.onclick = () => {
    composer.setRangeText(symbol, composer.selectionStart, composer.selectionEnd, 'end');
    composer.focus();
    composer.dispatchEvent(new Event('input'));
  };
  $('#emoji-panel').append(button);
}
$('#smile').onclick = () => setEmoji($('#emoji-panel').hidden);
document.addEventListener('pointerdown', event => {
  if (!event.target.closest('#smile, #emoji-panel')) setEmoji(false);
});

function closeLookup() {
  $('#lookup').hidden = true;
  query.value = '';
  for (const row of matching) row.classList.remove('match');
  matching = [];
}

function highlight(jump = true, offset = 0) {
  const needle = query.value.trim().toLocaleLowerCase();
  for (const row of matching) row.classList.remove('match');
  matching = needle ? [...$('#messages').querySelectorAll('.message')].filter(row =>
    row.querySelector('.body').textContent.toLocaleLowerCase().includes(needle)) : [];
  const total = matching.length;
  searchIndex = total ? (searchIndex + offset + total) % total : 0;
  $('#matches').textContent = total ? (searchIndex + 1) + ' / ' + total : needle ? '无结果' : '';
  const row = matching[searchIndex];
  if (row) {
    row.classList.add('match');
    if (jump) row.scrollIntoView({ block: 'center' });
  }
}

$('#find').onclick = () => {
  $('#lookup').hidden = false;
  highlight();
  query.focus();
};
query.oninput = () => {
  searchIndex = 0;
  highlight();
};
query.onkeydown = event => {
  if (event.key === 'Enter' && !event.isComposing) highlight(true, event.shiftKey ? -1 : 1);
};
$('.prev').onclick = () => highlight(true, -1);
$('.next').onclick = () => highlight(true, 1);
$('#dismiss').onclick = () => {
  closeLookup();
  composer.focus();
};
document.addEventListener('keydown', event => {
  if (!state.me || account.open || center.open || event.isComposing) return;
  if (event.key === 'Escape') {
    if (!$('#emoji-panel').hidden) setEmoji(false);
    else if (!$('#lookup').hidden) closeLookup();
    else if (document.activeElement === $('#search')) return;
    else if (state.peer) select(0);
  } else if ((event.ctrlKey || event.metaKey) && event.key.toLowerCase() === 'k') {
    event.preventDefault();
    if (state.peer && mobile.matches) $('#find').click();
    else $('#search').focus();
  }
});
Promise.resolve(client.start()).catch(error => {
  state.status = 'signedOut';
  updateLogin();
  report(error);
});
