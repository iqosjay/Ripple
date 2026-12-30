import { platforms } from './history.js';

const when = new Intl.DateTimeFormat('zh-CN', {
  month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', hour12: false
});

function transferText(t) {
  switch (t.state) {
    case 1: return t.incoming ? '请求同步加密聊天记录' : '等待对方设备授权';
    case 2: return '同步中 · 已同步 ' + t.count + ' 条消息';
    case 3: return t.count > 0n ? '已同步 ' + t.count + ' 条加密消息' : '同步完成，没有新增可恢复的消息';
    case 4: return '请求已拒绝或取消';
    default: return '请求已失效';
  }
}

export function notificationRows({ applications, center, transfer }, recent) {
  const rows = applications.filter(a => !recent.has(a.id)).map(a => ({
    ...a, pending: a.incoming, unreadKey: a.incoming ? a.id : '',
    text: a.group ? '申请加入「' + a.title + '」' : a.incoming ? '请求添加你为好友' : '已发送好友申请，等待对方同意'
  }));
  rows.push(...recent.values());
  if (center) {
    const local = center.devices.find(d => d.platform === 6);
    for (const d of center.devices) {
      if (d === local || d.login_ms < local.login_ms) continue;
      const id = 'login/' + d.platform + '/' + d.login_ms;
      rows.push({ category: 'security', id, unreadKey: id, platform: d.platform, time: Number(d.login_ms),
        name: platforms[d.platform], text: '新设备登录' });
    }
    for (const t of center.tickets) {
      const pending = t.incoming && t.state <= 2 && transfer !== t.id;
      const key = 'sync/' + t.created_ms + '/' + t.peer + '/' + t.state;
      rows.push({ category: 'security', id: t.id, platform: t.peer, time: Number(t.created_ms), ticket: t,
        name: platforms[t.peer], text: transferText(t), pending, unreadKey: pending || !t.incoming && t.state > 2 ? key : '' });
    }
  }
  return rows.sort((a, b) => Number(!!b.pending) - Number(!!a.pending) || b.time - a.time);
}

export function notificationCenter({ client, element, icon, avatar, select, scheduleRead, showNotice }) {
  const $ = selector => document.querySelector(selector);
  const panel = $('#center');
  const content = $('#center-content');
  const bell = $('#notifications');
  const badge = $('#notifications span');
  const tabs = $('#center-tabs');
  const feedback = $('#center-feedback');
  const recent = new Map();
  const seen = new Set();
  let state;
  let tab = 'all';
  let view = 'list';
  let previous = 'list';
  let selected;
  let owner;
  let busy;
  let expiry;
  let failure = '';
  let generation = 0;

  // Never persist a notification body, transfer ID, account ID or verification code.
  function saveSeen() {
    if (!owner) return;
    try {
      sessionStorage.setItem('ripple.notices', JSON.stringify({ owner, seen: [...seen].slice(-1024) }));
    } catch { /* Tracking is optional in private browsing. */ }
  }

  function restoreSeen() {
    if (owner || !state.center) return;
    owner = String(state.center.devices.find(d => d.platform === 6).login_ms);
    try {
      const record = JSON.parse(sessionStorage.getItem('ripple.notices'));
      if (record?.owner === owner && Array.isArray(record.seen)) for (const key of record.seen) seen.add(key);
    } catch { /* Keep the in-memory set. */ }
  }

  function deviceIcon(platform) {
    const symbol = element('span', 'avatar device');
    symbol.append(icon(platform === 1 ? 'phone' : 'computer'));
    symbol.setAttribute('aria-hidden', 'true');
    return symbol;
  }

  function action(label, onClick, primary = false, disabled = false) {
    const button = element('button', primary ? 'pill primary' : 'pill', label);
    button.disabled = disabled;
    button.onclick = onClick;
    return button;
  }

  function card(image, name, text, time) {
    const node = element('article', 'event');
    const who = element('strong', '', name);
    who.dir = 'auto';
    node.append(image, who, element('time', '', when.format(time)), element('p', '', text));
    return node;
  }

  function buttons(row, ...controls) {
    const bar = element('div', 'event-actions');
    bar.append(...controls);
    row.append(bar);
  }

  function navigate(next, ticket) {
    if (next === 'detail') previous = view === 'devices' ? 'devices' : 'list';
    selected = ticket?.id;
    view = next;
    failure = '';
    if (!panel.open) {
      panel.showModal();
      client.refreshCenter();
    }
    draw();
    content.scrollTop = 0;
    $('#center-title').focus({ preventScroll: true });
  }

  async function run(key, task) {
    if (busy || state.status !== 'online') return;
    const token = generation;
    busy = key;
    failure = '';
    draw();
    try {
      await task(token);
    } catch (error) {
      if (token !== generation) return;
      failure = error.code ? error.message : '操作未完成，请重新查看设备或申请状态';
      if (!panel.open) showNotice(failure);
    } finally {
      if (token === generation) {
        busy = '';
        draw();
      }
    }
  }

  function decide(item, accepted) {
    run(item.id, async token => {
      await client.decide(item, accepted);
      if (token !== generation) return;
      recent.set(item.id, { ...item, accepted, pending: false, unreadKey: '', time: Date.now(),
        text: (accepted ? '已同意' : '已拒绝') + (item.group ? '加入「' + item.title + '」' : '好友申请') });
    });
  }

  function renderEvent(item, disabled) {
    const image = item.platform ? deviceIcon(item.platform) : avatar(item);
    const row = card(image, item.name, item.text, item.time);
    row.dataset.row = item.id;
    if (item.platform) {
      if (!item.ticket) buttons(row, action('查看设备', () => navigate('devices')));
      else if (item.ticket.state <= 2) buttons(row, action('查看详情', () => navigate('detail', item.ticket), true));
    } else if (item.pending) {
      buttons(row, action('拒绝', () => decide(item, false), false, disabled),
        action('同意', () => decide(item, true), true, disabled));
    } else if (item.accepted && !item.group && state.dialogs.some(d => d.peer === item.peer)) {
      buttons(row, action('发送消息', () => { panel.close(); select(item.peer); }, true));
    }
    return row;
  }

  function request(device) {
    run('request', async token => {
      await client.transfer('request', device);
      if (token !== generation || !panel.open || view !== 'devices') return;
      const ticket = state.center.tickets.find(t => !t.incoming && t.peer === device.platform && t.state <= 2);
      if (ticket) navigate('detail', ticket);
    });
  }

  function devices(disabled) {
    const items = [element('p', 'explainer', '选择能查看旧私聊的设备，并在两台设备上核对安全码。只会同步那台设备能解密的历史。')];
    if (!state.center) return items;
    const { devices, tickets } = state.center;
    const ordered = [...devices].sort((a, b) => Number(b.platform === 6) - Number(a.platform === 6));
    for (const d of ordered) {
      const local = d.platform === 6;
      const row = card(deviceIcon(d.platform), platforms[d.platform], local ? '当前设备' : '已登录', Number(d.login_ms));
      row.dataset.row = 'platform-' + d.platform;
      if (!local) {
        const active = tickets.find(t => !t.incoming && t.peer === d.platform && t.state <= 2);
        buttons(row, active ? action('查看同步', () => navigate('detail', active), true)
          : action('请求同步', () => request(d), true, disabled));
      }
      items.push(row);
    }
    if (devices.length === 1) items.push(element('p', 'explainer',
      '暂无其他已登录设备。若原有设备已经退出登录，无法恢复它独有的私聊记录。'));
    return items;
  }

  function details(disabled) {
    const t = state.center?.tickets.find(ticket => ticket.id === selected);
    if (!t) return [element('p', 'explainer', '此请求已失效，请返回查看设备。')];
    const detail = card(deviceIcon(t.peer), platforms[t.peer], transferText(t), Number(t.created_ms));
    const items = [detail];
    if (t.state > 2) {
      if (t.state === 3) items.push(element('p', 'explainer', '仅能恢复授权设备可读的历史。其他消息可尝试从另一台设备同步。'));
      return items;
    }
    const active = state.transfer === t.id;
    if (t.state === 2 && (!t.incoming || active)) {
      items.push(element('progress'), element('p', 'explainer', t.incoming
        ? '可关闭此窗口继续聊天，请保持此标签页打开。停止同步后，另一台设备仍可查看已同步的消息。'
        : '请保持授权设备在线。已同步的消息将自动显示。'));
      // The source must compare codes again after a reconnect.
      if (!t.incoming) items.push(element('div', 'fingerprint', t.code));
    } else {
      items.push(element('p', 'explainer', t.incoming
        ? '允许后，这台设备能读取你以前的私聊和附件。请当面核对两台设备上的安全码。'
        : '请在另一台设备的通知中心打开这条请求，核对两边的安全码。'),
      element('div', 'fingerprint', t.code),
      element('p', 'security-note', '仅在两边完全一致时同意。请勿将安全码发给他人。'));
    }
    const controls = element('div', 'auth-controls');
    controls.dataset.row = t.id;
    if (t.incoming && !active) {
      controls.append(action('安全码一致，允许同步', () => run(t.id, () => client.transfer('approve', t)), true, disabled));
    }
    if (t.incoming && active && t.state === 2) {
      controls.append(action('停止同步', event => {
        event.currentTarget.disabled = true;
        client.stopTransfer(t.id);
      }));
    }
    if (!active) controls.append(action(t.state === 2 ? '停止同步' : t.incoming ? '拒绝' : '取消请求',
      () => run(t.id, () => client.transfer('reject', t)), false, disabled));
    items.push(controls);
    return items;
  }

  function draw() {
    clearTimeout(expiry);
    if (!state) return;
    const rows = notificationRows(state, recent);
    const list = rows.filter(row => tab === 'all' || row.category === tab);
    const viewing = panel.open && !document.hidden;
    if (viewing && view === 'list') {
      for (const item of list) if (item.unreadKey) seen.add(item.unreadKey);
      saveSeen();
    }
    const count = rows.filter(row => row.unreadKey && !seen.has(row.unreadKey)).length;
    const pending = rows.some(row => row.pending);
    badge.hidden = !count && !pending;
    badge.textContent = count > 99 ? '99+' : count ? String(count) : '';
    bell.setAttribute('aria-label', '通知中心' + (count ? '，' + count + ' 条新通知' : pending ? '，有待处理申请' : ''));
    const tickets = state.center?.tickets || [];
    const missing = state.dialogs.some(d => d.missing);
    $('#restore-banner').hidden = !state.center || seen.has('later') || tickets.some(t => !t.incoming && (t.state <= 2 || t.state === 3)) ||
      !(missing || state.fresh && state.center.devices.length > 1);
    if (state.status === 'online') {
      const deadlines = tickets.filter(t => t.state <= 2).map(t => Number(t.expires_ms));
      if (deadlines.length) {
        const delay = Math.min(...deadlines) - Date.now() - state.offset + 250;
        expiry = setTimeout(() => client.refreshCenter(), Math.max(1000, delay));
      }
    }
    if (!panel.open) return;
    const listView = view === 'list';
    $('#center-title').textContent = listView ? '通知中心' : view === 'devices' ? '设备与安全' : '同步聊天记录';
    $('#center-back').hidden = listView;
    $('#center-security').hidden = tabs.hidden = !listView;
    for (const button of tabs.children) button.setAttribute('aria-pressed', String(button.dataset.kind === tab));
    const error = state.status !== 'online' ? '等待重新连接…' : failure || state.centerError;
    feedback.hidden = !error;
    feedback.textContent = error;
    if (error && state.status === 'online') feedback.append(action('刷新', () => { failure = ''; client.refreshCenter(); }));
    const disabled = !!busy || state.status !== 'online';
    const items = [];
    if (listView) {
      let section;
      for (const item of list) {
        const title = item.pending ? '待处理' : '最近的通知';
        if (section !== title) items.push(element('h3', '', title));
        section = title;
        items.push(renderEvent(item, disabled));
      }
      if (!items.length) {
        const empty = element('div', 'no-result');
        const labels = { all: '暂无通知', friends: '暂无好友申请', groups: '暂无入群申请', security: '暂无安全通知' };
        empty.append(icon('bell'), element('p', '', state.center || error ? labels[tab] : '正在加载…'));
        items.push(empty);
      }
    } else items.push(...(view === 'devices' ? devices(disabled) : details(disabled)));
    const focused = document.activeElement;
    const focusId = focused.closest('[data-row]')?.dataset.row;
    const label = focusId ? focused.textContent : '';
    content.replaceChildren(...items);
    if (focusId) {
      const target = items.find(item => item.dataset.row === focusId);
      [...target?.querySelectorAll('button') || []].find(b => b.textContent === label)?.focus({ preventScroll: true });
    }
  }

  function update(next) {
    const prior = state;
    state = next;
    restoreSeen();
    if (prior?.applications !== next.applications) {
      for (const item of prior?.applications || []) {
        if (!item.incoming && !next.applications.some(a => a.id === item.id) && next.dialogs.some(d => d.peer === item.peer)) {
          recent.set(item.id, { ...item, text: '已通过你的好友申请', accepted: true, unreadKey: 'accepted/' + item.id });
        }
      }
    }
    if (prior?.center !== next.center && next.center && prior?.center && !panel.open) {
      const before = new Set(notificationRows(prior, recent).map(item => item.id));
      const added = notificationRows(next, recent).find(row => row.category === 'security' && row.unreadKey && !before.has(row.id));
      if (added) showNotice(added.name + ' · ' + added.text);
    }
    if (!prior || prior.center !== next.center || prior.centerError !== next.centerError ||
        prior.status !== next.status || prior.transfer !== next.transfer || prior.applications !== next.applications ||
        prior.dialogs.length !== next.dialogs.length) draw();
  }

  function reset() {
    ++generation;
    clearTimeout(expiry);
    if (owner) {
      try { sessionStorage.removeItem('ripple.notices'); } catch { /* Storage can be unavailable. */ }
    }
    owner = undefined;
    busy = selected = state = undefined;
    recent.clear();
    seen.clear();
    panel.close();
    content.replaceChildren();
    feedback.replaceChildren();
    badge.hidden = true;
    $('#restore-banner').hidden = true;
  }

  const openDevices = () => navigate('devices');
  const back = () => navigate(view === 'detail' ? previous : 'list');
  bell.onclick = () => { tab = 'all'; navigate('list'); };
  $('#center-close').onclick = () => panel.close();
  $('#center-back').onclick = back;
  $('#center-security').onclick = openDevices;
  $('#center-title').tabIndex = -1;
  $('#security').onclick = () => { $('#account').close(); openDevices(); };
  $('#restore').onclick = openDevices;
  $('#later').onclick = () => { seen.add('later'); saveSeen(); draw(); };
  for (const button of tabs.children) button.onclick = () => { tab = button.dataset.kind; navigate('list'); };
  panel.oncancel = event => { if (view !== 'list') { event.preventDefault(); back(); } };
  panel.onclose = () => { content.replaceChildren(); scheduleRead(); };
  document.addEventListener('visibilitychange', draw);
  return { get open() { return panel.open; }, devices: openDevices, reset, update };
}
