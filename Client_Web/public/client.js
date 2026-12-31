import { Link, NetworkError, uuid } from './rpc.js';
import { generateSecret, publicKey } from './encryption.js';
import { display, listDialogs, pages, prepare, roomId, listApplications, decideApplication } from './messages.js';
import { grantsFor, hex, readCenter, requestHistory, reviewHistory } from './history.js';
import { Delivery } from './delivery.js';
import * as vault from './session.js';

const initial = status => ({
  status, me: null, dialogs: [], peer: 0, messages: [], outbox: [], loading: false, hasMore: false, error: '',
  applications: [], center: null, centerError: '', transfer: '', fresh: false, offset: 0
});
const rejected = error => [100, 102].includes(error.code);
const same = (a, b) => a.length === b.length && a.every((byte, i) => byte === b[i]);
const byTime = (a, b) => a.time - b.time || (BigInt(a.id) < BigInt(b.id) ? -1 : 1);
const activity = ['', '正在输入', '正在录音', '正在录制视频', 'Thinking'];
const hasNewHistory = (previous, next) => next.tickets.some(t => !t.incoming && t.state > 2 && t.count > 0n &&
  !previous?.tickets.some(p => p.id === t.id && p.state > 2));

export class RippleClient {
  #state = initial('starting');
  #credentials;
  #notify;
  #link;
  #attempt;
  #refresh;
  #renewal;
  #pending = new Map();
  #active = new Map();
  #reads = new Set();
  #reading = new Set();
  #retry;
  #backoff = 700;
  #watch;
  #paused;
  #roomVersion = 0;
  #cursor;
  #names = new Map();
  #typingPeer = 0;
  #renewAt = 0;
  #idle;
  #locked = false;
  #saving = Promise.resolve();
  #writing = false;
  #logoutNotice = '';
  #revision = 0;
  #sending;

  constructor(onState) {
    this.#notify = onState;
    window.addEventListener('online', () => this.reconnect());
    window.addEventListener('pagehide', () => {
      this.#locked = false;
      this.#detach();
    });
    window.addEventListener('pageshow', event => { if (event.persisted) location.reload(); });
    document.addEventListener('visibilitychange', () => {
      if (document.hidden) this.typing(false);
      else if (this.#state.status === 'offline') this.reconnect();
      else if (this.#state.status === 'online') this.#invalidate();
    });
  }

  #set(changes) {
    this.#state = { ...this.#state, ...changes };
    this.#notify(this.#state);
  }

  async start() {
    try {
      if (!crypto.subtle || !navigator.locks || !window.indexedDB) throw Error('需要支持安全存储的现代浏览器');
      // One owner per browser profile avoids two tabs racing a refresh-token rotation.
      await new Promise((resolve, reject) => {
        navigator.locks.request('ripple-session', { ifAvailable: true }, lock => {
          if (!lock) return reject(Error('涟音已在其他标签页打开，请关闭后刷新此页'));
          this.#locked = true;
          resolve();
          return new Promise(done => window.addEventListener('pagehide', () => {
            this.#saving.then(done, done);
          }, { once: true }));
        }).catch(reject);
      });
      this.#credentials = await vault.restore();
    } catch (error) {
      this.#set({ status: 'signedOut', error: error.message || '无法读取浏览器会话' });
      return;
    }
    if (!this.#credentials) {
      this.#set({ status: 'signedOut' });
      return;
    }
    this.#set({ me: this.#profile(), status: 'connecting' });
    await this.reconnect();
  }

  #profile() {
    const account = this.#credentials.session.account;
    return { id: account.profile.user_id, name: account.profile.nickname, email: account.email };
  }

  #detach() {
    this.#sending = null;
    clearTimeout(this.#renewal);
    clearTimeout(this.#retry);
    clearTimeout(this.#watch);
    clearTimeout(this.#paused);
    this.#retry = null;
    this.#watch = null;
    this.#paused = null;
    clearTimeout(this.#idle);
    this.#typingPeer = 0;
    const link = this.#link;
    link?.lifetime.abort();
    clearTimeout(link?.reconcile);
    this.#link = null;
    this.#refresh = null;
    this.#reading.clear();
    this.#reads.clear();
    ++this.#revision;
    ++this.#roomVersion;
    link?.close();
    for (const item of this.#active.values()) clearTimeout(item.timer);
    this.#active.clear();
  }

  #offline(link) {
    if (!link || this.#link !== link) return;
    this.#detach();
    // A password login may still be committing its first session to IndexedDB.
    if (!this.#credentials) return;
    this.#set({ status: 'offline', loading: false, transfer: '',
      dialogs: this.#state.dialogs.map(item => ({ ...item, activity: '' })) });
    this.#retryLater();
  }

  #retryLater() {
    if (!this.#locked || this.#state.status !== 'offline' || this.#attempt || this.#writing || this.#retry) return;
    this.#retry = setTimeout(() => this.reconnect(), this.#backoff);
    this.#backoff = Math.min(this.#backoff * 2, 20000);
  }

  #check(link) {
    if (!link || link !== this.#link) throw new NetworkError();
  }

  async #forget(message = '') {
    this.#detach();
    this.#logoutNotice = message;
    const credentials = this.#credentials;
    this.#credentials = null;
    this.#pending.clear();
    this.#names.clear();
    this.#cursor = undefined;
    // Empty the UI immediately, but allow login only after the durable erase commits.
    this.#set(initial('clearing'));
    this.#saving = this.#saving.catch(() => {}).then(() => {
      credentials?.secret.fill(0);
      return vault.clear();
    });
    try {
      await this.#saving;
    } catch {
      this.#set({ ...initial('clearFailed'), error: '未能清除浏览器中的登录信息和私聊密钥。请检查存储权限后重试，暂时不要关闭此页。' });
      return;
    }
    this.#logoutNotice = '';
    this.#set({ ...initial('signedOut'), error: message });
  }

  async #remember(link, data) {
    this.#check(link);
    const first = !this.#credentials;
    this.#writing = true;
    const write = this.#saving = this.#saving.catch(() => {}).then(() => vault.save(data));
    try {
      await write;
      // A committed session survives network loss. An explicit logout supersedes it.
      if (this.#saving !== write || !this.#locked) throw new NetworkError();
      this.#credentials = data;
      if (first) this.#set({ me: this.#profile(), status: this.#link === link ? 'connecting' : 'offline' });
      this.#check(link);
    } finally {
      this.#writing = false;
      this.#retryLater();
    }
  }

  #scheduleRenewal(link) {
    clearTimeout(this.#renewal);
    const until = Number(this.#credentials.session.access_expires_at) - link.timeOffset - Date.now();
    // Pings keep TLS open but don't renew the login or the subscriptions.
    this.#renewal = setTimeout(() => {
      this.#renew(link).catch(() => this.#offline(link));
    }, Math.max(1000, until - 60000));
  }

  async #renew(link) {
    this.#check(link);
    if (this.#refresh) return this.#refresh;
    const current = this.#credentials;
    const task = (async () => {
      const { session } = await link.call('refresh_session', {
        refresh_token: current.session.refresh_token, operation_id: current.operation
      });
      if (!same(session.session_id, current.session.session_id) ||
          session.account.profile.user_id !== current.session.account.profile.user_id) throw Error('会话不匹配');
      await this.#remember(link, { ...current, session, operation: uuid() });
      if (this.#state.status === 'online') {
        this.#scheduleRenewal(link);
        this.#invalidate();
      }
    })();
    this.#refresh = task;
    try {
      await task;
    } catch (error) {
      if (link === this.#link && rejected(error)) await this.#forget('登录已失效，请重新登录');
      throw error;
    } finally {
      if (this.#refresh === task) this.#refresh = null;
    }
  }

  async #call(link, name, args) {
    this.#check(link);
    const current = this.#credentials;
    try {
      return await link.call(name, args);
    } catch (error) {
      if (!rejected(error) || !current) throw error;
      if (current === this.#credentials) await this.#renew(link);
      this.#check(link);
      return link.call(name, args);
    }
  }

  async #connect(login) {
    this.#detach();
    const link = this.#link = new Link();
    link.lifetime = new AbortController();
    link.outboxRevision = 0;
    const device = this.#credentials?.device || uuid();
    this.#set({ status: 'connecting', error: '' });
    try {
      await link.connect(device, e => this.#event(link, e), () => this.#offline(link));
      if (login) {
        const secret = await generateSecret();
        const password = new TextEncoder().encode(login.password);
        let result;
        try {
          result = await link.call('password_login', { email: login.email, password });
        } catch (error) {
          secret.fill(0);
          throw error;
        } finally {
          password.fill(0);
          login.password = '';
        }
        try {
          await this.#remember(link, { session: result.session, secret, device, operation: uuid() });
        } catch (error) {
          if (this.#credentials || error instanceof NetworkError) throw error;
          secret.fill(0);
          // Release the newly allocated platform slot if this browser cannot keep its key.
          try { await link.call('logout'); } catch { /* The transport may already be closed. */ }
          throw Error('无法保存登录信息，请检查浏览器的存储权限和可用空间。');
        }
      } else {
        const current = this.#credentials.session;
        try {
          const result = await link.call('resume_session', { access_token: current.access_token });
          if (!same(result.session_id, current.session_id) ||
              result.account.profile.user_id !== current.account.profile.user_id) throw Error('会话不匹配');
          current.account = result.account;
        } catch (error) {
          if (!rejected(error)) throw error;
          await this.#renew(link);
        }
      }
      this.#check(link);
      await this.#call(link, 'publish_device_key', { public_key: await publicKey(this.#credentials.secret) });
      this.#check(link);
      link.delivery = new Delivery(this.#credentials, link.lifetime.signal, (m, args) => this.#call(link, m, args));
      this.#backoff = 700;
      this.#scheduleRenewal(link);
      this.#set({ status: 'online', me: this.#profile(), error: '', fresh: !!login || this.#state.fresh, offset: link.timeOffset });
      await this.#sync(link);
    } catch (error) {
      this.#offline(link);
      if (login && !this.#credentials && this.#state.status === 'connecting') {
        this.#set(initial('signedOut'));
        throw error;
      }
    }
  }

  async login(email, password) {
    if (!this.#locked) throw Error('未获得浏览器会话，请关闭其他涟音标签页后刷新');
    if (this.#state.status !== 'signedOut' || this.#credentials || this.#attempt) return;
    await this.#attemptConnect({ email, password });
  }

  async reconnect() {
    if (!this.#locked || !this.#credentials || this.#attempt || this.#writing || this.#state.status === 'online') return;
    await this.#attemptConnect();
  }

  async #attemptConnect(login) {
    this.#attempt = this.#connect(login);
    try {
      await this.#attempt;
    } finally {
      this.#attempt = null;
      this.#retryLater();
    }
  }

  async logout() {
    if (this.#state.status === 'clearFailed') return this.#forget(this.#logoutNotice);
    if (!this.#credentials) return;
    const device = this.#credentials.device;
    const link = this.#link;
    let localOnly = !link || this.#state.status !== 'online';
    if (!localOnly) {
      try { await link.call('logout'); }
      catch (error) {
        if (error instanceof NetworkError) localOnly = true;
        else if (!rejected(error)) throw error;
      }
    }
    if (this.#credentials?.device !== device) return;
    await this.#forget(localOnly ? '已在本机退出。网页版可能仍占用一个登录名额，请联网后重新登录网页版并退出。' : '');
  }

  #event(link, event) {
    if (this.#link !== link) return;
    if (event.revoked) {
      this.#offline(link);
    } else if (event.chat_action) {
      const { peer_id, action, ttl_ms } = event.chat_action;
      if (!activity[action] && action !== 0) return;
      if (action && ((peer_id === 1) !== (action === 4))) return;
      clearTimeout(this.#active.get(peer_id)?.timer);
      const update = text => this.#set({ dialogs: this.#state.dialogs.map(item =>
        item.peer === peer_id ? { ...item, activity: text } : item) });
      this.#active.delete(peer_id);
      if (action && ttl_ms) {
        const timer = setTimeout(() => {
          this.#active.delete(peer_id);
          update('');
        }, Math.min(ttl_ms, action === 4 ? 115000 : 6000));
        this.#active.set(peer_id, { text: activity[action], timer });
      }
      update(this.#active.get(peer_id)?.text || '');
    } else this.#invalidate();
  }

  #invalidate() {
    const link = this.#link;
    if (!link || this.#state.status !== 'online' || this.#watch) return;
    this.#watch = setTimeout(() => {
      this.#watch = null;
      this.#sync(link).catch(() => this.#offline(link));
    }, 50);
  }

  async #sync(link) {
    if (link.sync) {
      link.again = true;
      return link.sync;
    }
    link.sync = (async () => {
      do {
        clearTimeout(link.reconcile);
        link.again = false;
        const call = (m, a) => this.#call(link, m, a);
        const { dialogs, contacts, groups } = await listDialogs(this.#credentials, call, this.#state.dialogs);
        this.#check(link);
        // Subscribe first. Wake-ups are hints, only the committed account cursor advances.
        const changed = await link.delivery.catchUp();
        const revision = link.outboxRevision;
        const pending = await link.delivery.drain();
        this.#check(link);
        if (changed) link.again = true;
        for (const item of dialogs) item.activity = this.#active.get(item.peer)?.text || '';
        if (this.#state.peer && !dialogs.some(item => item.peer === this.#state.peer)) {
          this.typing(false);
          this.#resetReads();
          this.#cursor = null;
          this.#names.clear();
          ++this.#roomVersion;
          this.#set({ dialogs, peer: 0, messages: [], hasMore: false, loading: false });
        } else this.#set({ dialogs });
        const restored = await this.#center(link, call, contacts, groups);
        const reload = restored || link.receivedHistory;
        link.receivedHistory = false;
        if (this.#state.peer) await this.#history(link, false, reload);
        this.#check(link);
        if (revision === link.outboxRevision) {
          const preparing = this.#state.outbox.filter(item => item.preparing);
          const active = pending.filter(item => !preparing.some(draft => draft.replacing === item.id));
          this.#set({ outbox: [...active, ...preparing] });
        } else link.again = true;
        const waiting = pending.some(item => item.stage !== 'failed');
        link.delay = waiting ? Math.min(12000, (link.delay || 500) * 2) : 0;
        link.reconcile = setTimeout(() => this.#invalidate(), link.delay || 30000);
      } while (link.again && link === this.#link);
    })();
    try { await link.sync; } finally { link.sync = null; }
  }

  async #center(link, call, contacts, groups) {
    const revision = ++this.#revision;
    const credentials = this.#credentials;
    const [security, social] = await Promise.allSettled([
      call('security_center').then(result => readCenter(credentials, result)),
      listApplications(this.#state.me.id, contacts, groups, call)
    ]);
    this.#check(link);
    if (this.#revision !== revision) return false;
    const changes = { centerError: '' };
    let restored = false;
    if (security.status === 'fulfilled') {
      const previous = this.#state.center;
      changes.center = security.value;
      restored = hasNewHistory(previous, changes.center);
    } else changes.centerError = '无法刷新设备与安全信息';
    if (social.status === 'fulfilled') changes.applications = social.value;
    else changes.centerError = '无法刷新申请，请稍后重试';
    this.#set(changes);
    return restored;
  }

  refreshCenter() {
    this.#invalidate();
  }

  async decide(item, accept) {
    const link = this.#link;
    if (this.#state.status !== 'online') throw new NetworkError();
    if (!this.#state.applications.some(a => a.id === item.id && a.incoming && a.peer === item.peer)) {
      throw Error('申请状态已变化，请重新查看');
    }
    try {
      await decideApplication(item, accept, (m, a) => this.#call(link, m, a));
      this.#check(link);
      this.#set({ applications: this.#state.applications.filter(a => a.id !== item.id) });
    } finally {
      if (this.#link === link) this.#invalidate();
    }
  }

  stopTransfer(id) {
    if (this.#state.transfer === id) this.#sending?.abort();
  }

  async transfer(action, row) {
    const link = this.#link;
    if (this.#state.status !== 'online') throw new NetworkError();
    if (this.#state.transfer) throw Error('正在处理另一项同步操作');
    const call = (m, a) => this.#call(link, m, a);
    const update = center => {
      this.#check(link);
      ++this.#revision;
      // A local cancellation can end a partially delivered transfer before the inbox event.
      link.receivedHistory ||= hasNewHistory(this.#state.center, center);
      this.#set({ center });
    };
    const sending = action === 'approve' ? new AbortController() : null;
    this.#sending = sending;
    this.#set({ transfer: row.id || 'request' });
    try {
      const next = action === 'request' ? await requestHistory(this.#credentials, call, row)
        : await reviewHistory(this.#credentials, call, row, action === 'approve', update, sending?.signal);
      update(next);
    } finally {
      if (this.#link === link) {
        this.#sending = null;
        this.#set({ transfer: '' });
        this.#invalidate();
      }
    }
  }

  async select(peer) {
    if (peer && !this.#state.dialogs.some(x => x.peer === peer)) return;
    this.typing(false);
    ++this.#roomVersion;
    this.#cursor = null;
    this.#names.clear();
    this.#resetReads();
    this.#set({ peer, messages: [], hasMore: false, loading: !!peer, error: '' });
    if (!peer) return;
    if (this.#state.status !== 'online') {
      this.#set({ loading: false });
      return;
    }
    try { await this.#history(this.#link); }
    catch (error) {
      if (peer === this.#state.peer) this.#set({ loading: false });
      throw error;
    }
  }

  async loadOlder() {
    if (!this.#cursor || this.#state.loading || this.#state.status !== 'online') return;
    this.#set({ loading: true });
    try { await this.#history(this.#link, true); }
    finally { this.#set({ loading: false }); }
  }

  async #history(link, older = false, restored = false) {
    const { peer } = this.#state;
    const version = this.#roomVersion;
    if (!peer) return;
    const credentials = this.#credentials;
    const me = this.#profile().id;
    const request = (m, a) => this.#call(link, m, a);
    const page = { limit: peer > 0 ? 64 : 40, cursor: older ? this.#cursor : new Uint8Array() };
    const [result, members] = await Promise.all([
      request('get_history', { conversation_id: roomId(me, peer), pagination: { page }, include_media: peer > 0 }),
      peer < 0 && !older ? pages(request, 'list_members', 'members', 128, { group_id: -peer }) : null
    ]);
    if (version !== this.#roomVersion) return;
    if (members) this.#names = new Map(members.filter(m => m.user).map(m => [m.user.user_id, m.user.nickname]));
    // Re-read the visible history window after authorization, including pages above the tail.
    if (restored && peer > 1 && this.#state.messages.some(m => m.missing)) {
      while (result.messages.length < this.#state.messages.length && result.page?.next_cursor?.length) {
        const pagination = { page: { limit: page.limit, cursor: result.page.next_cursor } };
        const more = await request('get_history', { conversation_id: roomId(me, peer), pagination, include_media: true });
        if (version !== this.#roomVersion) return;
        if (!more.messages.length) break;
        result.messages.push(...more.messages);
        result.page = more.page;
      }
    }
    const grants = peer > 1 ? await grantsFor(credentials.secret, result.messages, request) : new Map();
    const rows = await Promise.all(result.messages.map(m => display(credentials, peer, m, this.#names, grants.get(m))));
    if (version !== this.#roomVersion) return;
    const messages = rows.sort(byTime);
    const changes = { messages, loading: false };
    // Keep older pages when only the tail changes, including read receipts.
    if (older) {
      const merged = new Map([...messages, ...this.#state.messages].map(m => [m.id, m]));
      changes.messages = [...merged.values()].sort(byTime);
    } else if (rows.length === page.limit && this.#state.messages.length > rows.length) {
      const first = BigInt(rows[0].id);
      const prefix = this.#state.messages.filter(m => BigInt(m.id) < first);
      if (prefix.length) changes.messages = [...prefix, ...rows];
    }
    if (older || changes.messages === messages) this.#cursor = result.page?.next_cursor;
    changes.hasMore = !!this.#cursor?.length;
    if (peer > 0) {
      const room = roomId(me, peer);
      changes.messages = changes.messages.filter(row => !link.delivery.deleted(room, row.id));
    }
    if (peer < 0 && changes.messages.length) {
      const latest = changes.messages.at(-1);
      changes.dialogs = this.#state.dialogs.map(d => d.peer === peer
        ? { ...d, preview: latest.text, time: latest.time } : d).sort((a, b) => b.time - a.time);
    }
    this.#set(changes);
  }

  async #queue(link, peer, text, replaced) {
    const operation = uuid();
    const token = hex(operation);
    const item = { operation: token, peer, text, own: true, time: Date.now() + link.timeOffset, stage: 'sending' };
    const optimistic = { ...item, id: 'local/' + token, preparing: true, replacing: replaced?.id };
    this.#set({ outbox: [...this.#state.outbox.filter(row => row !== replaced), optimistic] });
    try {
      const request = await prepare(this.#credentials, peer, text, (m, args) => this.#call(link, m, args), operation);
      this.#check(link);
      const id = await link.delivery.enqueue(item, request, replaced?.id);
      this.#check(link);
      ++link.outboxRevision;
      link.delay = 0;
      this.#set({ outbox: this.#state.outbox.map(row => row === optimistic ? { ...item, id } : row) });
      this.#invalidate();
    } catch (error) {
      if (this.#state.outbox.includes(optimistic)) {
        this.#set({ outbox: this.#state.outbox.flatMap(row => row === optimistic ? (replaced ? [replaced] : []) : [row]) });
      }
      throw error;
    }
  }

  async retry(id) {
    if (this.#state.status !== 'online') throw new NetworkError();
    const item = this.#state.outbox.find(item => item.id === id);
    if (item?.stage !== 'failed' || this.#state.peer !== item.peer) return;
    await this.#queue(this.#link, item.peer, item.text, item);
  }

  async send(text) {
    const { peer, status } = this.#state;
    if (!peer || status !== 'online') throw new NetworkError();
    const link = this.#link;
    const request = (m, a) => this.#call(link, m, a);
    this.typing(false);
    if (peer > 1) return this.#queue(link, peer, text);
    let item = this.#pending.get(peer);
    if (item?.text !== text) {
      const body = await prepare(this.#credentials, peer, text, request);
      this.#check(link);
      item = { text, body };
      this.#pending.set(peer, item);
    }
    try {
      await request('send_message', item.body);
      this.#pending.delete(peer);
      this.#invalidate();
    } catch (error) {
      if (error.code) this.#pending.delete(peer);
      throw error;
    }
  }

  typing(active) {
    const { peer } = this.#state;
    clearTimeout(this.#idle);
    const send = (peer_id, action) => {
      const link = this.#link;
      if (!link || this.#state.status !== 'online') return;
      this.#call(link, 'set_chat_action', { peer_id, action }).catch(() => {});
    };
    if (!active || peer !== this.#typingPeer) {
      if (this.#typingPeer) send(this.#typingPeer, 0);
      this.#typingPeer = 0;
    }
    if (!active || peer <= 1 || this.#state.status !== 'online') return;
    if (!this.#typingPeer || performance.now() >= this.#renewAt) {
      this.#typingPeer = peer;
      this.#renewAt = performance.now() + 3000;
      send(peer, 1);
    }
    this.#idle = setTimeout(() => this.typing(false), 4000);
  }

  #resetReads() {
    clearTimeout(this.#paused);
    this.#paused = null;
    this.#reads.clear();
  }

  markRead(ids) {
    if (this.#state.status !== 'online' || !this.#state.peer) return;
    const { peer, messages, me } = this.#state;
    const visible = new Set(ids.map(String));
    for (const row of messages) {
      if (visible.has(row.id) && !row.own && !row.read && !row.unavailable &&
          !this.#reading.has(peer + '/' + row.id)) this.#reads.add(row.id);
    }
    if (!this.#reads.size || this.#paused) return;
    this.#paused = setTimeout(async () => {
      this.#paused = null;
      if (peer !== this.#state.peer || !this.#link) return;
      const rows = [...this.#reads];
      this.#reads.clear();
      const link = this.#link;
      for (const id of rows) this.#reading.add(peer + '/' + id);
      try {
        for (let start = 0; start < rows.length; start += 64) {
          await this.#call(link, 'report_read', { conversation_id: roomId(me.id, peer),
            message_ids: rows.slice(start, start + 64).map(BigInt) });
        }
        if (link === this.#link && peer === this.#state.peer) {
          this.#set({ messages: this.#state.messages.map(m => rows.includes(m.id) ? { ...m, read: true } : m) });
        }
      } catch {
        // A fresh history read will retry only if still visible and authorized.
      } finally {
        for (const id of rows) this.#reading.delete(peer + '/' + id);
      }
    }, 120);
  }
}
