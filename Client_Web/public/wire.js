import schema from '../.generated/schema.js';

const types = schema.types;
export const layer = schema.layer;
export const limit = 1024 * 1024;
const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
const vector = 0x1cb5c415;
const flagMask = fields => fields.reduce((bits, m) => m.optional || m.encoding === 'flag' ? bits | 1 << m.tag : bits, 0);
const layout = type => type.layouts.findLast(item => item.since <= layer);
const valid = ok => { if (!ok) throw Error('无效的 RL 数据'); };

// A record containing a choice exposes the selected arm directly, as in the RL test client.
export function encode(name, value) {
  let data = new Uint8Array(256);
  let view = new DataView(data.buffer);
  let pos = 0;
  function reserve(n) {
    valid(n <= limit - pos);
    if (pos + n > data.length) {
      const next = new Uint8Array(Math.min(limit, Math.max(pos + n, 2 * data.length)));
      next.set(data);
      data = next;
      view = new DataView(data.buffer);
    }
    const start = pos;
    pos += n;
    return start;
  }
  function word(v) {
    valid(Number.isInteger(v) && v >= -2147483648 && v <= 4294967295);
    const start = reserve(4);
    view.setUint32(start, v, true);
  }
  function field(m, item) {
    if (m.list) {
      valid(!item || Array.isArray(item));
      word(vector);
      word(item?.length ?? 0);
      for (const sub of item ?? []) write(m.type, sub);
    } else if (m.encoding === 'varuint' || m.encoding === 'varulong') {
      let x = BigInt(item ?? 0);
      valid(x === BigInt.asUintN(m.encoding === 'varuint' ? 32 : 64, x));
      do {
        const index = reserve(1);
        data[index] = Number(x & 127n) | (x > 127n ? 128 : 0);
        x >>= 7n;
      } while (x);
    } else write(m.type, item);
  }
  function write(type, item) {
    if (type === 'bool') return word(item ? 0x997275b5 : 0xbc799737);
    if (type === 'i32' || type === 'u32' || types[type]?.kind === 'enum') {
      const n = item ?? 0;
      valid(type === 'u32' ? n >= 0 : n <= 2147483647);
      return word(n);
    }
    if (type === 'i64' || type === 'u64') {
      valid(typeof item === 'bigint' || Number.isSafeInteger(item ?? 0));
      const x = BigInt(item ?? 0);
      valid(x === (type === 'i64' ? BigInt.asIntN(64, x) : BigInt.asUintN(64, x)));
      const index = reserve(8);
      view.setBigUint64(index, x, true);
      return;
    }
    if (type === 'string' || type === 'bytes') {
      const bytes = type === 'string' ? encoder.encode(item ?? '') : item ?? new Uint8Array();
      valid(bytes instanceof Uint8Array && bytes.length <= limit);
      const header = bytes.length < 254 ? 1 : 4;
      const index = reserve((bytes.length + header + 3) & ~3);
      if (header === 1) data[index] = bytes.length;
      else view.setUint32(index, (bytes.length << 8) | 254, true);
      data.set(bytes, index + header);
      return;
    }
    const decl = types[type];
    const fields = { ...item };
    if (decl.kind === 'choice') {
      const m = decl.members.find(m => Object.hasOwn(fields, m.name));
      valid(m && Object.keys(fields).length === 1);
      if (!m.constructor) word(m.tag);
      return field(m, fields[m.name]);
    }
    const shape = layout(decl);
    word(shape.id);
    const at = flagMask(shape.members) ? reserve(4) : -1;
    let flags = 0;
    for (const m of shape.members) {
      const nested = types[m.type];
      let v = fields[m.name];
      if (nested?.kind === 'choice') {
        const arms = nested.members.filter(arm => Object.hasOwn(fields, arm.name));
        valid(arms.length <= 1);
        if (arms.length) {
          const key = arms[0].name;
          v = { [key]: fields[key] };
          delete fields[key];
        }
      }
      delete fields[m.name];
      if (m.encoding === 'flag') {
        if (v) flags |= 1 << m.tag;
        continue;
      }
      if (m.optional) {
        if (v == null) continue;
        flags |= 1 << m.tag;
      }
      field(m, v);
    }
    valid(Object.keys(fields).length === 0);
    if (at >= 0) view.setUint32(at, flags, true);
  }
  write(name, value);
  return data.slice(0, pos);
}

export function decode(name, data) {
  valid(data instanceof Uint8Array && data.length <= limit);
  const view = new DataView(data.buffer, data.byteOffset, data.length);
  let pos = 0;
  let budget = 262144;
  const take = n => { valid(n <= data.length - pos); pos += n; return pos - n; };
  const word = () => view.getUint32(take(4), true);
  function field(m) {
    if (m.list) {
      valid(word() === vector);
      const count = word();
      valid(count <= (data.length - pos) && (budget -= count) >= 0);
      return Array.from({ length: count }, () => read(m.type));
    }
    if (m.encoding === 'varuint' || m.encoding === 'varulong') {
      const bits = m.encoding === 'varuint' ? 32 : 64;
      let value = 0n;
      for (let shift = 0; shift < bits; shift += 7) {
        const byte = data[take(1)];
        value |= BigInt(byte & 127) << BigInt(shift);
        if (byte < 128) {
          valid((shift === 0 || byte !== 0) && value === BigInt.asUintN(bits, value));
          return bits === 32 ? Number(value) : value;
        }
      }
      valid(false);
    }
    return read(m.type);
  }
  function read(type) {
    if (type === 'bool') {
      const n = word();
      valid(n === 0x997275b5 || n === 0xbc799737);
      return n === 0x997275b5;
    }
    if (type === 'i32' || types[type]?.kind === 'enum') return view.getInt32(take(4), true);
    if (type === 'u32') return word();
    if (type === 'i64') return view.getBigInt64(take(8), true);
    if (type === 'u64') return view.getBigUint64(take(8), true);
    if (type === 'bytes' || type === 'string') {
      let size = data[take(1)];
      valid(size !== 255);
      let header = 1;
      if (size === 254) {
        header = 4;
        const at = take(3);
        size = data[at] + (data[at + 1] << 8) + (data[at + 2] << 16);
        valid(size >= 254);
      }
      const index = take(size);
      const raw = data.slice(index, index + size);
      for (let i = (size + header) % 4; i && i < 4; i++) valid(data[take(1)] === 0);
      return type === 'string' ? decoder.decode(raw) : raw;
    }
    const decl = types[type];
    const tag = word();
    if (decl.kind === 'choice') {
      const m = decl.members.find(m => (m.constructor ? layout(types[m.type]).id : m.tag) === tag);
      valid(m);
      if (m.constructor) pos -= 4;
      return { [m.name]: field(m) };
    }
    const shape = layout(decl);
    valid(tag === shape.id);
    const mask = flagMask(shape.members);
    const flags = mask ? word() : 0;
    valid(!(flags & ~mask));
    const result = {};
    for (const m of shape.members) {
      const present = !!(flags & 1 << m.tag);
      if (m.encoding === 'flag') result[m.name] = present;
      else if (present || !m.optional) {
        const value = field(m);
        if (types[m.type]?.kind === 'choice') Object.assign(result, value);
        else result[m.name] = value;
      }
    }
    return result;
  }
  const result = read(name);
  valid(pos === data.length);
  return result;
}
