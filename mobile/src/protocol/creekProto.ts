/**
 * Pure TypeScript port of scripts/creek_proto.py for the Zeblaze Btalk 3 GPS
 * (Creek Wearable BLE protocol, verified live with CRC-16/CCITT-FALSE).
 */

export const CREEK_SERVICE_UUID = "00000ff0-0000-1000-8000-00805f9b34fb";
export const CREEK_TX_CHAR_UUID = "00000001-0000-1000-8000-00805f9b34fb";
export const CREEK_RX_CHAR_UUID = "00000002-0000-1000-8000-00805f9b34fb";

export const CMD_DEVICE_INFO = 0x0001;
export const CMD_TIME = 0x0002;
export const CMD_USER_INFO = 0x0003;
export const CMD_LANGUAGE = 0x0004;
export const CMD_SYSTEM = 0x0006;
export const CMD_ALARM = 0x0007;
export const CMD_DISTURB = 0x0008;
export const CMD_SCREEN = 0x0009;
export const CMD_STANDING = 0x000d;
export const CMD_HEALTH = 0x000e;
export const CMD_MENSTRUAL = 0x000f;
export const CMD_WEATHER = 0x0012;
export const CMD_SPORT_TYPE = 0x0015;
export const CMD_WATCH_DIAL = 0x0016;
export const CMD_FIND_PHONE = 0x0018;
export const CMD_QUICK_CARD = 0x001a;
export const CMD_WORLD_TIME = 0x001b;
export const CMD_CONTACTS = 0x001c;
export const CMD_TABLE = 0x001e;
export const CMD_CONTACTS_SOS = 0x001f;
export const CMD_LOG = 0x0020;
export const CMD_SENSOR = 0x0021;
export const CMD_MTU = 0x0022;
export const CMD_BUTTON_CROWN = 0x0023;
export const CMD_FOCUS_MODE = 0x0025;
export const CMD_APP_LIST = 0x0026;
export const CMD_MESSAGE = 0x0113;

export const OPERATE_INQUIRE = 1;
export const OPERATE_SET = 2;
export const DIAL_OP_SET = 1;
export const DIAL_OP_DELETE = 2;

export function crc16CcittFalse(data: Uint8Array): number {
  let crc = 0xffff;
  for (let i = 0; i < data.length; i++) {
    crc ^= data[i] << 8;
    for (let b = 0; b < 8; b++) {
      crc = crc & 0x8000 ? ((crc << 1) ^ 0x1021) & 0xffff : (crc << 1) & 0xffff;
    }
  }
  return crc;
}

// ── Hex / Bytes helpers ───────────────────────────────────────────────────────

export function bytesToHex(bytes: Uint8Array): string {
  let out = "";
  for (let i = 0; i < bytes.length; i++) {
    out += bytes[i].toString(16).padStart(2, "0");
  }
  return out;
}

export function hexToBytes(hex: string): Uint8Array {
  const clean = hex.replace(/[^0-9a-fA-F]/g, "");
  const out = new Uint8Array(Math.floor(clean.length / 2));
  for (let i = 0; i < out.length; i++) {
    out[i] = parseInt(clean.slice(i * 2, i * 2 + 2), 16);
  }
  return out;
}

function concatBytes(parts: Uint8Array[]): Uint8Array {
  const total = parts.reduce((acc, p) => acc + p.length, 0);
  const out = new Uint8Array(total);
  let off = 0;
  for (const p of parts) {
    out.set(p, off);
    off += p.length;
  }
  return out;
}

function encodeUtf8(str: string): Uint8Array {
  const out: number[] = [];
  for (let i = 0; i < str.length; i++) {
    const code = str.charCodeAt(i);
    if (code < 0x80) out.push(code);
    else if (code < 0x800) {
      out.push(0xc0 | (code >> 6), 0x80 | (code & 0x3f));
    } else {
      out.push(0xe0 | (code >> 12), 0x80 | ((code >> 6) & 0x3f), 0x80 | (code & 0x3f));
    }
  }
  return new Uint8Array(out);
}

function decodeAscii(bytes: Uint8Array): string {
  let s = "";
  for (let i = 0; i < bytes.length; i++) {
    s += String.fromCharCode(bytes[i]);
  }
  return s;
}

// ── Minimal Protobuf Codec ────────────────────────────────────────────────────

export function pbEncodeVarint(value: number): Uint8Array {
  let v = BigInt(Math.trunc(value));
  if (v < 0n) v = BigInt.asUintN(64, v);
  const out: number[] = [];
  while (true) {
    const b = Number(v & 0x7fn);
    v >>= 7n;
    if (v > 0n) out.push(b | 0x80);
    else {
      out.push(b);
      break;
    }
  }
  return new Uint8Array(out);
}

export function pbFieldVarint(fieldNum: number, value: number): Uint8Array {
  return concatBytes([pbEncodeVarint((fieldNum << 3) | 0), pbEncodeVarint(value)]);
}

export function pbFieldBytes(fieldNum: number, data: Uint8Array): Uint8Array {
  return concatBytes([
    pbEncodeVarint((fieldNum << 3) | 2),
    pbEncodeVarint(data.length),
    data,
  ]);
}

export function pbFieldString(fieldNum: number, text: string): Uint8Array {
  return pbFieldBytes(fieldNum, encodeUtf8(text));
}

export function pbFieldBool(fieldNum: number, flag: boolean): Uint8Array {
  return pbFieldVarint(fieldNum, flag ? 1 : 0);
}

function readVarint(buf: Uint8Array, pos: number): [number, number] {
  let val = 0n;
  let shift = 0n;
  while (pos < buf.length) {
    const b = buf[pos++];
    val |= BigInt(b & 0x7f) << shift;
    if ((b & 0x80) === 0) return [Number(val), pos];
    shift += 7n;
  }
  throw new Error("Truncated varint");
}

export type PbMap = Record<number, (number | Uint8Array)[]>;

export function pbDecode(buf: Uint8Array): PbMap | null {
  let pos = 0;
  const out: PbMap = {};
  while (pos < buf.length) {
    try {
      const [tag, p1] = readVarint(buf, pos);
      pos = p1;
      const fn = tag >>> 3;
      const wt = tag & 7;
      if (fn === 0) return null;
      if (wt === 0) {
        const [v, p2] = readVarint(buf, pos);
        pos = p2;
        (out[fn] ??= []).push(v);
      } else if (wt === 2) {
        const [ln, p2] = readVarint(buf, pos);
        pos = p2;
        if (pos + ln > buf.length) return null;
        (out[fn] ??= []).push(buf.slice(pos, pos + ln));
        pos += ln;
      } else if (wt === 5) {
        if (pos + 4 > buf.length) return null;
        const view = new DataView(buf.buffer, buf.byteOffset + pos, 4);
        (out[fn] ??= []).push(view.getUint32(0, true));
        pos += 4;
      } else if (wt === 1) {
        if (pos + 8 > buf.length) return null;
        const view = new DataView(buf.buffer, buf.byteOffset + pos, 8);
        (out[fn] ??= []).push(Number(view.getBigUint64(0, true)));
        pos += 8;
      } else {
        return null;
      }
    } catch {
      return null;
    }
  }
  return out;
}

export function pbPretty(buf: Uint8Array, depth = 0): unknown {
  const parsed = pbDecode(buf);
  if (!parsed) return { _raw_hex: bytesToHex(buf) };
  const res: Record<string, unknown> = {};
  const keys = Object.keys(parsed)
    .map(Number)
    .sort((a, b) => a - b);
  for (const fn of keys) {
    const rendered = parsed[fn].map((v) => {
      if (v instanceof Uint8Array) {
        if (v.length === 0) return "";
        const isAscii = v.length >= 2 && v.every((c) => c >= 32 && c < 127);
        if (isAscii) return decodeAscii(v);
        if (depth < 3 && v.length >= 2) {
          const sub = pbDecode(v);
          if (sub && Object.keys(sub).length > 0) return pbPretty(v, depth + 1);
        }
        return bytesToHex(v);
      }
      return v;
    });
    res[String(fn)] = rendered.length === 1 ? rendered[0] : rendered;
  }
  return res;
}

// ── Creek Frame Builder & Reassembler ─────────────────────────────────────────

export interface CreekFrame {
  seq: number;
  direction: number;
  version: number;
  cmdId: number;
  totalLen: number;
  reserved: Uint8Array;
  payload: Uint8Array;
  crcValid: boolean | null;
}

export function buildFrame(
  cmdId: number,
  payload: Uint8Array = new Uint8Array(0),
  opts?: { seq?: number; mtu?: number; includeEmptyCrc?: boolean }
): Uint8Array[] {
  const seq = (opts?.seq ?? 1) & 0xff;
  const mtu = opts?.mtu ?? 244;
  const includeEmptyCrc = opts?.includeEmptyCrc ?? true;
  const totalLen = 11 + payload.length;

  const header = new Uint8Array(11);
  header[0] = 0xc1;
  header[1] = seq;
  header[2] = 1; // direction: request
  header[3] = 1; // version
  header[4] = (cmdId >> 8) & 0xff;
  header[5] = cmdId & 0xff;
  header[6] = totalLen & 0xff;
  header[7] = (totalLen >> 8) & 0xff;
  header[8] = 0;
  header[9] = 0;
  header[10] = 0;

  const raw =
    payload.length === 0 && includeEmptyCrc
      ? concatBytes([header, new Uint8Array([0, 0])])
      : concatBytes([header, payload]);

  if (raw.length <= mtu) return [raw];

  const packets: Uint8Array[] = [raw.slice(0, mtu)];
  let offset = mtu;
  const chunkSize = mtu - 2;
  while (offset < raw.length) {
    const chunk = raw.slice(offset, offset + chunkSize);
    offset += chunk.length;
    const ctrl = offset >= raw.length ? 0xc3 : 0xc2;
    const pkt = new Uint8Array(2 + chunk.length);
    pkt[0] = ctrl;
    pkt[1] = seq;
    pkt.set(chunk, 2);
    packets.push(pkt);
  }
  return packets;
}

export class FrameReassembler {
  private inflight = new Map<number, { totalLen: number; chunks: Uint8Array[] }>();

  feed(packet: Uint8Array): CreekFrame | null {
    if (packet.length < 2) return null;
    const ctrl = packet[0];
    const seq = packet[1];
    if (ctrl === 0xc1 && packet.length >= 11) {
      const tlen = packet[6] | (packet[7] << 8);
      if (packet.length >= tlen) return this.finalize(packet);
      this.inflight.set(seq, { totalLen: tlen, chunks: [packet] });
      return null;
    }
    if (ctrl === 0xc2 && this.inflight.has(seq)) {
      this.inflight.get(seq)!.chunks.push(packet.slice(2));
      return null;
    }
    if (ctrl === 0xc3 && this.inflight.has(seq)) {
      const entry = this.inflight.get(seq)!;
      this.inflight.delete(seq);
      entry.chunks.push(packet.slice(2));
      return this.finalize(concatBytes(entry.chunks));
    }
    return null;
  }

  private finalize(raw: Uint8Array): CreekFrame {
    const tlen = raw[6] | (raw[7] << 8);
    const cmdId = (raw[4] << 8) | raw[5];
    const hasCrc = raw.length === tlen + 2;
    let crcValid: boolean | null = null;
    let payload: Uint8Array;
    if (hasCrc) {
      const expected = raw[raw.length - 2] | (raw[raw.length - 1] << 8);
      crcValid = expected === crc16CcittFalse(raw.slice(0, raw.length - 2));
      payload = raw.slice(11, raw.length - 2);
    } else {
      payload = raw.slice(11, tlen);
    }
    return {
      seq: raw[1],
      direction: raw[2],
      version: raw[3],
      cmdId,
      totalLen: tlen,
      reserved: raw.slice(8, 11),
      payload,
      crcValid,
    };
  }
}

// ── Payload Builders & Decoders ───────────────────────────────────────────────

export function buildInquirePayload(): Uint8Array {
  return pbFieldVarint(1, OPERATE_INQUIRE);
}

export function buildTimeSyncPayload(now: Date = new Date()): Uint8Array {
  const offsetMin = -now.getTimezoneOffset();
  const weekday = (now.getDay() + 6) % 7; // Mon=0..Sun=6
  const timeMsg = concatBytes([
    pbFieldVarint(1, now.getFullYear()),
    pbFieldVarint(2, now.getMonth() + 1),
    pbFieldVarint(3, now.getDate()),
    pbFieldVarint(4, now.getHours()),
    pbFieldVarint(5, now.getMinutes()),
    pbFieldVarint(6, now.getSeconds()),
    pbFieldVarint(7, weekday),
    pbFieldVarint(8, Math.floor(now.getTime() / 1000)),
    pbFieldVarint(9, offsetMin),
  ]);
  return concatBytes([pbFieldVarint(1, OPERATE_SET), pbFieldBytes(2, timeMsg)]);
}

export function buildFindWatchPayload(start = true): Uint8Array {
  return concatBytes([pbFieldVarint(1, OPERATE_SET), pbFieldBool(3, start)]);
}

export function buildScreenSetPayload(opts: {
  level?: number;
  showInterval?: number;
  raiseWrist?: boolean;
  aodSwitch?: boolean;
}): Uint8Array {
  const parts: Uint8Array[] = [pbFieldVarint(1, OPERATE_SET)];
  if (opts.level !== undefined) {
    parts.push(pbFieldVarint(2, Math.max(0, Math.min(100, Math.round(opts.level)))));
    parts.push(pbFieldBool(8, true));
  }
  if (opts.showInterval !== undefined) {
    parts.push(pbFieldVarint(3, Math.round(opts.showInterval)));
  }
  if (opts.aodSwitch !== undefined) {
    parts.push(pbFieldBool(5, opts.aodSwitch));
  }
  if (opts.raiseWrist !== undefined) {
    parts.push(pbFieldBool(6, opts.raiseWrist));
  }
  return concatBytes(parts);
}

export function buildDialSetPayload(dialName: string): Uint8Array {
  return concatBytes([pbFieldVarint(1, DIAL_OP_SET), pbFieldString(2, dialName)]);
}

export function buildDialDeletePayload(dialName: string): Uint8Array {
  return concatBytes([pbFieldVarint(1, DIAL_OP_DELETE), pbFieldString(2, dialName)]);
}

export function buildNotifyPushPayload(
  title: string,
  content: string,
  appId = "com.watchic.app",
  remindType = 14 // 14 = Fitbeing (0 = NULL crashes watch firmware)
): Uint8Array {
  // Match verified FitBeing capture (fields 1, 2, 3, 4, 5, 6, 8 only)
  return concatBytes([
    pbFieldVarint(1, OPERATE_SET),
    pbFieldVarint(2, 0), // Android
    pbFieldVarint(3, 0), // ALLOW
    pbFieldVarint(4, remindType),
    pbFieldString(5, title),
    pbFieldString(6, content),
    pbFieldString(8, appId),
  ]);
}

export function buildWeatherPushPayload(opts: {
  curTemp: number;
  maxTemp: number;
  minTemp: number;
  city?: string;
  weatherType?: number;
}): Uint8Array {
  const now = new Date();
  const detail = concatBytes([
    pbFieldVarint(1, now.getMonth() + 1),
    pbFieldVarint(2, now.getDate()),
    pbFieldVarint(3, now.getHours()),
    pbFieldVarint(4, now.getMinutes()),
    pbFieldVarint(5, (now.getDay() + 6) % 7),
    pbFieldVarint(6, opts.weatherType ?? 32), // SUNNY
    pbFieldVarint(7, opts.curTemp),
    pbFieldVarint(8, opts.maxTemp),
    pbFieldVarint(9, opts.minTemp),
    pbFieldString(10, opts.city ?? "Local"),
    pbFieldVarint(14, 48),
    pbFieldBool(21, true),
  ]);
  return concatBytes([
    pbFieldVarint(1, OPERATE_SET),
    pbFieldBool(2, true),
    pbFieldBytes(3, detail),
  ]);
}

export interface WatchDialInfo {
  type: number;
  slot: number;
  sizeBytes: number;
  name: string;
}

export interface WatchDialsReply {
  installedCount: number;
  maxSlots: number;
  totalBytes: number;
  freeBytes: number;
  active: string;
  dials: WatchDialInfo[];
}

export function decodeWatchDials(payload: Uint8Array): WatchDialsReply {
  const parsed = pbDecode(payload) ?? {};
  const dials: WatchDialInfo[] = [];
  for (const item of parsed[10] ?? []) {
    if (item instanceof Uint8Array) {
      const d = pbDecode(item) ?? {};
      dials.push({
        type: typeof d[1]?.[0] === "number" ? d[1][0] : 0,
        slot: typeof d[2]?.[0] === "number" ? d[2][0] : 0,
        sizeBytes: typeof d[3]?.[0] === "number" ? d[3][0] : 0,
        name: d[4]?.[0] instanceof Uint8Array ? decodeAscii(d[4][0]) : "",
      });
    }
  }
  return {
    installedCount: typeof parsed[5]?.[0] === "number" ? parsed[5][0] : dials.length,
    maxSlots: typeof parsed[4]?.[0] === "number" ? parsed[4][0] : 12,
    totalBytes: typeof parsed[11]?.[0] === "number" ? parsed[11][0] : 3112960,
    freeBytes: typeof parsed[12]?.[0] === "number" ? parsed[12][0] : 1474560,
    active: parsed[14]?.[0] instanceof Uint8Array ? decodeAscii(parsed[14][0]) : "",
    dials,
  };
}

export interface ScreenSettings {
  level: number;
  showInterval: number;
  raiseWrist: boolean;
  aodSwitch: boolean;
}

export function decodeScreenSettings(payload: Uint8Array): ScreenSettings {
  const parsed = pbDecode(payload) ?? {};
  return {
    level: typeof parsed[3]?.[0] === "number" ? parsed[3][0] : 29,
    showInterval: typeof parsed[4]?.[0] === "number" ? parsed[4][0] : 10,
    aodSwitch: Boolean(parsed[6]?.[0] ?? 1),
    raiseWrist: Boolean(parsed[7]?.[0] ?? 1),
  };
}

export interface DeviceInfo {
  deviceId: number;
  firmwareVersion: string;
  batteryPct: number;
  batteryMv: number;
  gnssModule: string;
  screen: string;
  screenRadius: number;
  fontVersion: string;
  colorId: number;
  photoSlots: number;
  hardware: Record<string, boolean>;
}

const HW_FIELD_MAP: [number, string][] = [
  [1, "Heart Rate Sensor"],
  [2, "Accelerometer"],
  [3, "Gyroscope"],
  [4, "Physical Buttons"],
  [5, "LCD Display"],
  [6, "Touch Panel"],
  [7, "Vibration Motor"],
  [8, "Microphone"],
  [9, "Speaker"],
  [10, "GNSS / GPS"],
  [11, "NOR Flash"],
  [12, "NAND Flash"],
];

export function decodeDeviceInfo(payload: Uint8Array): DeviceInfo {
  const parsed = pbDecode(payload) ?? {};
  let batteryPct = 100;
  let batteryMv = 4346;
  if (parsed[11]?.[0] instanceof Uint8Array) {
    const bat = pbDecode(parsed[11][0]) ?? {};
    if (typeof bat[1]?.[0] === "number") batteryMv = bat[1][0];
    if (typeof bat[3]?.[0] === "number") batteryPct = bat[3][0];
  }
  let screen = "466×466";
  let screenRadius = 233;
  if (parsed[19]?.[0] instanceof Uint8Array) {
    const scr = pbDecode(parsed[19][0]) ?? {};
    if (typeof scr[1]?.[0] === "number" && typeof scr[2]?.[0] === "number") {
      screen = `${scr[1][0]}×${scr[2][0]}`;
    }
    if (typeof scr[3]?.[0] === "number") screenRadius = scr[3][0];
  }
  const fwMaj = typeof parsed[2]?.[0] === "number" ? parsed[2][0] : 1;
  const fwMin = typeof parsed[3]?.[0] === "number" ? parsed[3][0] : 0;
  const fwMic = typeof parsed[4]?.[0] === "number" ? parsed[4][0] : 0;
  const fMaj = typeof parsed[13]?.[0] === "number" ? parsed[13][0] : 1;
  const fMin = typeof parsed[14]?.[0] === "number" ? parsed[14][0] : 0;
  const fMic = typeof parsed[15]?.[0] === "number" ? parsed[15][0] : 109;
  const hardware: Record<string, boolean> = {};
  const hwSub = parsed[17]?.[0] instanceof Uint8Array ? pbDecode(parsed[17][0]) ?? {} : {};
  for (const [fn, label] of HW_FIELD_MAP) {
    hardware[label] = Boolean(hwSub[fn]?.[0]);
  }
  return {
    deviceId: typeof parsed[1]?.[0] === "number" ? parsed[1][0] : 4058,
    firmwareVersion: `${fwMaj}.${fwMin}.${fwMic}`,
    batteryPct,
    batteryMv,
    gnssModule:
      parsed[18]?.[0] instanceof Uint8Array ? decodeAscii(parsed[18][0]) : "UC6228CI",
    screen,
    screenRadius,
    fontVersion: `${fMaj}.${fMin}.${fMic}`,
    colorId: typeof parsed[21]?.[0] === "number" ? parsed[21][0] : 13,
    photoSlots: typeof parsed[22]?.[0] === "number" ? parsed[22][0] : 2,
    hardware,
  };
}

export interface UserGoals {
  exerciseMin: number;
  sleepHours: number;
  calories: number;
  steps: number;
  distanceM: number;
}

export function decodeUserGoals(payload: Uint8Array): UserGoals {
  const parsed = pbDecode(payload) ?? {};
  const g = parsed[5]?.[0] instanceof Uint8Array ? pbDecode(parsed[5][0]) ?? {} : {};
  return {
    exerciseMin: typeof g[1]?.[0] === "number" ? g[1][0] : 30,
    sleepHours: typeof g[2]?.[0] === "number" ? g[2][0] : 8,
    calories: typeof g[3]?.[0] === "number" ? g[3][0] : 350,
    steps: typeof g[4]?.[0] === "number" ? g[4][0] : 8000,
    distanceM: typeof g[5]?.[0] === "number" ? g[5][0] : 5000,
  };
}

export function buildAlarmSetPayload(opts: {
  alarmId?: number;
  hour: number;
  minute: number;
  enabled: boolean;
  repeat?: boolean[];
  name?: string;
}): Uint8Array {
  const days = opts.repeat && opts.repeat.length === 7 ? opts.repeat : [true, true, true, true, true, false, false];
  const parts: Uint8Array[] = [
    pbFieldVarint(1, opts.alarmId ?? 1),
    pbFieldVarint(2, 1), // DISP_ON
    pbFieldVarint(3, 0), // GET_UP
    pbFieldVarint(4, Math.max(0, Math.min(23, Math.round(opts.hour)))),
    pbFieldVarint(5, Math.max(0, Math.min(59, Math.round(opts.minute)))),
    pbFieldBool(6, opts.enabled),
  ];
  for (const d of days) parts.push(pbFieldBool(7, d));
  parts.push(pbFieldBool(8, false), pbFieldVarint(9, 3), pbFieldVarint(10, 10), pbFieldBool(11, true));
  if (opts.name) parts.push(pbFieldString(12, opts.name));
  return concatBytes([
    pbFieldVarint(1, OPERATE_SET),
    pbFieldVarint(2, 1),
    pbFieldBytes(3, concatBytes(parts)),
  ]);
}

export function buildDisturbSetPayload(opts: {
  enabled: boolean;
  startHour?: number;
  startMinute?: number;
  endHour?: number;
  endMinute?: number;
  disturbId?: number;
}): Uint8Array {
  const itemParts: Uint8Array[] = [
    pbFieldVarint(1, opts.disturbId ?? 1),
    pbFieldVarint(2, opts.startHour ?? 23),
    pbFieldVarint(3, opts.startMinute ?? 0),
    pbFieldVarint(4, opts.endHour ?? 7),
    pbFieldVarint(5, opts.endMinute ?? 0),
  ];
  for (let i = 0; i < 7; i++) itemParts.push(pbFieldBool(6, true));
  itemParts.push(pbFieldBool(7, opts.enabled));

  return concatBytes([
    pbFieldVarint(1, OPERATE_SET),
    pbFieldVarint(2, 1),
    pbFieldBool(3, opts.enabled),
    pbFieldBytes(4, concatBytes(itemParts)),
    pbFieldVarint(5, opts.enabled ? 1 : 2), // switch_type: 1=ON, 2=OFF
  ]);
}

// ── Hidden / Engineering Commands (0x0006, 0x0020, 0x0021, 0x0026) ──────────

export type SystemAction =
  | "restart"
  | "powerOff"
  | "factoryReset"
  | "btInfoClean"
  | "airplaneMode"
  | "otaMode";

const SYSTEM_FIELD_NUM: Record<SystemAction, number> = {
  restart: 1,
  powerOff: 2,
  factoryReset: 3,
  btInfoClean: 4,
  airplaneMode: 5,
  otaMode: 6,
};

export function buildSystemOperatePayload(action: SystemAction): Uint8Array {
  return pbFieldBool(SYSTEM_FIELD_NUM[action], true);
}

export type LogTranType = 0 | 1 | 2; // 0=NORMAL, 1=REBOOT, 2=COREDUMP

export function buildLogOperatePayload(logType: LogTranType, start = true): Uint8Array {
  return concatBytes([
    pbFieldVarint(1, start ? 0 : 1),
    pbFieldVarint(2, logType),
  ]);
}

export const APP_LIST_NAMES: Record<number, string> = {
  0: "Activity",
  1: "Workout",
  2: "Exercise Log",
  3: "Heart Rate",
  4: "Sleep",
  5: "Temperature",
  6: "Stress",
  7: "SpO₂",
  8: "Cycle Tracking",
  9: "Take Photo",
  13: "Breathe",
  16: "Calendar",
  17: "Alarms",
  18: "Timers",
  19: "Stopwatch",
  20: "Calculator",
  21: "Phone",
  22: "Compass",
  23: "Barometer",
  24: "Weather",
  25: "Camera Remote",
  26: "Music",
  27: "World Clock",
  28: "Find Phone",
  29: "Settings",
  30: "SOS",
};

export interface WatchAppListReply {
  maxShow: number;
  appIds: number[];
}

export function decodePackedVarints(buf: Uint8Array): number[] {
  const out: number[] = [];
  let pos = 0;
  while (pos < buf.length) {
    try {
      const [val, next] = readVarint(buf, pos);
      pos = next;
      out.push(val);
    } catch {
      break;
    }
  }
  return out;
}

export function decodeAppList(payload: Uint8Array): WatchAppListReply {
  const p = pbDecode(payload) ?? {};
  const raw = p[4] ?? [];
  const ids: number[] = [];
  for (const v of raw) {
    if (typeof v === "number") {
      ids.push(v);
    } else if (v instanceof Uint8Array) {
      ids.push(...decodePackedVarints(v));
    }
  }
  return {
    maxShow: typeof p[3]?.[0] === "number" ? p[3][0] : 20,
    appIds: ids.length ? ids : [0, 1, 3, 4, 6, 7, 13, 17, 18, 19, 21, 24, 25, 26, 27, 28, 29],
  };
}

export function buildAppListSetPayload(appIds: number[]): Uint8Array {
  // Creek protocol_*_operate encodes repeated enums as packed varints in field 2
  const packed = concatBytes(appIds.map((id) => pbEncodeVarint(id)));
  return concatBytes([pbFieldVarint(1, OPERATE_SET), pbFieldBytes(2, packed)]);
}

export interface SensorAlgoVersions {
  hr: number;
  spo2: number;
  stress: number;
  hrv: number;
  pedo: number;
  calorie: number;
  distance: number;
  gesture: number;
  sleep: number;
  gnss: number;
  ext: string;
}

export function decodeSensorVersions(payload: Uint8Array): SensorAlgoVersions {
  const p = pbDecode(payload) ?? {};
  const num = (k: number) => (typeof p[k]?.[0] === "number" ? p[k][0] : 0);
  return {
    hr: num(2),
    spo2: num(3),
    stress: num(4),
    hrv: num(5),
    pedo: num(6),
    calorie: num(7),
    distance: num(8),
    gesture: num(10),
    sleep: num(14),
    gnss: num(15),
    ext: p[17]?.[0] instanceof Uint8Array ? decodeAscii(p[17][0]) : "",
  };
}

// ── Creek File Transfer Framing (0xD1..0xD4, from creek_upload_model.dart) ───

export const FILE_OP_START = 0xd1;
export const FILE_OP_MIDDLE = 0xd2;
export const FILE_OP_QUERY_INDEX = 0xd3;
export const FILE_OP_END = 0xd4;

function u32LeBytes(v: number): Uint8Array {
  return new Uint8Array([v & 0xff, (v >>> 8) & 0xff, (v >>> 16) & 0xff, (v >>> 24) & 0xff]);
}

export function buildFileStartPacket(
  remotePath: string,
  totalSize: number,
  prn = 8,
  seq = 0
): Uint8Array {
  const pathBytes = encodeUtf8(remotePath);
  return concatBytes([
    new Uint8Array([FILE_OP_START, seq & 0xff]),
    u32LeBytes(totalSize),
    u32LeBytes(totalSize),
    new Uint8Array([prn & 0xff]),
    pathBytes,
    new Uint8Array([0x00]),
  ]);
}

export function buildFileMiddlePackets(data: Uint8Array, mtu = 244): Uint8Array[] {
  const chunkSize = Math.max(16, mtu - 2);
  const out: Uint8Array[] = [];
  let pos = 0;
  let seq = 1;
  while (pos < data.length) {
    const chunk = data.subarray(pos, pos + chunkSize);
    pos += chunk.length;
    out.push(concatBytes([new Uint8Array([FILE_OP_MIDDLE, seq & 0xff]), chunk]));
    seq = (seq + 1) & 0xff;
  }
  return out;
}

export function buildFileEndPacket(data: Uint8Array, status = 0, seq = 0): Uint8Array {
  const crc = crc16CcittFalse(data);
  return concatBytes([
    new Uint8Array([FILE_OP_END, seq & 0xff, status & 0xff]),
    u32LeBytes(crc),
  ]);
}

// ── v1.0.6 Compiled Protocol Modules ──────────────────────────────────────────

function pbEncodeSignedInt32(value: number): Uint8Array {
  const v = value | 0;
  if (v >= 0) return pbEncodeVarint(v);
  // Two's complement 64-bit varint for negative int32 (protobuf int32 spec)
  let big = BigInt.asUintN(64, BigInt(v));
  const out: number[] = [];
  while (true) {
    const b = Number(big & 0x7fn);
    big >>= 7n;
    if (big > 0n) out.push(b | 0x80);
    else {
      out.push(b);
      break;
    }
  }
  return new Uint8Array(out);
}

function pbFieldSignedInt32(fieldNum: number, value: number): Uint8Array {
  return concatBytes([pbEncodeVarint((fieldNum << 3) | 0), pbEncodeSignedInt32(value)]);
}

function pbDecodeSignedInt32(v: unknown, fallback = 0): number {
  if (typeof v !== "number") return fallback;
  return v | 0;
}

// Quick Cards (0x001a) — card.pb.dart
export const QUICK_CARD_NAMES: Record<number, string> = {
  0: "Exercise",
  1: "Weather",
  2: "Suggest",
  3: "Dial",
  4: "Activity",
  5: "Heart Rate",
  6: "Sleep",
  7: "Steps",
  8: "SpO2",
  9: "Menstruation",
  10: "Measurement",
  11: "Recent Workout",
  12: "HRV",
  13: "UV",
  14: "Astronomy",
  15: "World Clock",
  16: "Alexa",
  18: "Stress",
  19: "Health Express",
  20: "Temperature",
  21: "Drink Assistant",
  22: "Training Load",
  23: "Health Snap",
  24: "Intensity Minutes",
  25: "Compass",
};

export interface QuickCardsState {
  max: number;
  min: number;
  cards: number[];
  supportedCards?: number[];
  lockedCards?: number[];
  statusCode?: number;
}

const CARD_SUPPORT_FIELD_MAP: [number, number][] = [
  [6, 0],   // Exercise
  [7, 1],   // Weather
  [8, 2],   // Suggest
  [9, 3],   // Dial
  [10, 4],  // Activity
  [11, 5],  // Heart Rate
  [12, 6],  // Sleep
  [13, 7],  // Steps
  [14, 8],  // SpO2
  [15, 9],  // Menstruation
  [16, 10], // Measurement
  [17, 11], // Recent Workout
  [18, 12], // HRV
  [19, 13], // UV
  [20, 14], // Astronomy
  [21, 15], // World Clock
  [22, 16], // Alexa
  [23, 18], // Stress
  [25, 19], // Health Express
  [26, 20], // Temperature
  [27, 21], // Drink Assistant
  [28, 22], // Training Load
  [29, 23], // Health Snap
  [30, 24], // Intensity Minutes
  [31, 25], // Compass
];

export function decodeQuickCards(payload: Uint8Array, statusCode = 0): QuickCardsState {
  const p = pbDecode(payload) ?? {};
  const max = typeof p[2]?.[0] === "number" ? p[2][0] : 8;
  const min = typeof p[3]?.[0] === "number" ? p[3][0] : 1;
  const cards: number[] = [];
  if (Array.isArray(p[5])) {
    for (const v of p[5]) {
      if (v instanceof Uint8Array) {
        cards.push(...decodePackedVarints(v));
      } else if (typeof v === "number") {
        cards.push(v);
      }
    }
  }
  const supportedCards: number[] = [];
  const lockedCards: number[] = [];
  for (const [fieldNum, cardId] of CARD_SUPPORT_FIELD_MAP) {
    const raw = p[fieldNum]?.[0];
    if (raw instanceof Uint8Array) {
      const sub = pbDecode(raw) ?? {};
      if (Boolean(sub[1]?.[0])) {
        supportedCards.push(cardId);
        if (sub[2]?.[0] !== undefined && !Boolean(sub[2][0])) {
          lockedCards.push(cardId);
        }
      }
    }
  }
  return {
    max,
    min,
    cards,
    supportedCards: supportedCards.length > 0 ? supportedCards : undefined,
    lockedCards: lockedCards.length > 0 ? lockedCards : undefined,
    statusCode,
  };
}

export function buildQuickCardsSetPayload(cards: number[]): Uint8Array {
  // card.pb.dart uses BuilderInfo::pc (packed repeated enum) for field 2
  const packed = concatBytes(cards.map((id) => pbEncodeVarint(id)));
  return concatBytes([
    pbFieldVarint(1, OPERATE_SET),
    pbFieldBytes(2, packed),
  ]);
}

// Button / Crown Long Press (0x0023) — hotKey.pb.dart (v1.0.6 supports 0..3)
export const CROWN_LONG_PRESS_OPTIONS: { id: number; label: string }[] = [
  { id: 0, label: "None" },
  { id: 1, label: "SOS Emergency" },
  { id: 2, label: "Workout" },
  { id: 3, label: "Alexa / Voice" },
];

export interface ButtonCrownState {
  longType: number;
  pauseWorkout: boolean;
  statusCode?: number;
}

export function decodeButtonCrown(payload: Uint8Array, statusCode = 0): ButtonCrownState {
  const p = pbDecode(payload) ?? {};
  return {
    longType: typeof p[2]?.[0] === "number" ? p[2][0] : 0,
    pauseWorkout: Boolean(p[3]?.[0]),
    statusCode,
  };
}

export function buildButtonCrownSetPayload(state: ButtonCrownState): Uint8Array {
  return concatBytes([
    pbFieldVarint(1, OPERATE_SET),
    pbFieldVarint(2, state.longType),
    pbFieldVarint(3, state.pauseWorkout ? 1 : 0),
  ]);
}

// Focus / Sleep Mode (0x0025) — focus.pb.dart
export interface FocusModeState {
  sleepModeSwitch: boolean;
  scheduleEnabled: boolean;
  startHour: number;
  startMinute: number;
  endHour: number;
  endMinute: number;
}

export function decodeFocusMode(payload: Uint8Array): FocusModeState {
  const p = pbDecode(payload) ?? {};
  const sub = p[3]?.[0] instanceof Uint8Array ? pbDecode(p[3][0]) ?? {} : {};
  return {
    sleepModeSwitch: Boolean(p[4]?.[0]),
    scheduleEnabled: Boolean(sub[1]?.[0]),
    startHour: typeof sub[2]?.[0] === "number" ? sub[2][0] : 22,
    startMinute: typeof sub[3]?.[0] === "number" ? sub[3][0] : 0,
    endHour: typeof sub[4]?.[0] === "number" ? sub[4][0] : 7,
    endMinute: typeof sub[5]?.[0] === "number" ? sub[5][0] : 0,
  };
}

export function buildFocusModeSetPayload(state: FocusModeState): Uint8Array {
  const sub = concatBytes([
    pbFieldVarint(1, state.scheduleEnabled ? 1 : 0),
    pbFieldVarint(2, state.startHour),
    pbFieldVarint(3, state.startMinute),
    pbFieldVarint(4, state.endHour),
    pbFieldVarint(5, state.endMinute),
  ]);
  return concatBytes([
    pbFieldVarint(1, OPERATE_SET),
    pbFieldBytes(2, sub),
    pbFieldVarint(3, state.sleepModeSwitch ? 1 : 0),
  ]);
}

// Stand-Up Reminder (0x000d) — standing.pb.dart
export interface StandingRemindState {
  enabled: boolean;
  notifyFlag: boolean;
  startHour: number;
  startMinute: number;
  endHour: number;
  endMinute: number;
}

export function decodeStandingRemind(payload: Uint8Array): StandingRemindState {
  const p = pbDecode(payload) ?? {};
  const sub = p[3]?.[0] instanceof Uint8Array ? pbDecode(p[3][0]) ?? {} : {};
  return {
    enabled: Boolean(sub[1]?.[0]),
    notifyFlag: sub[2]?.[0] !== undefined ? Boolean(sub[2][0]) : true,
    startHour: typeof sub[3]?.[0] === "number" ? sub[3][0] : 9,
    startMinute: typeof sub[4]?.[0] === "number" ? sub[4][0] : 0,
    endHour: typeof sub[5]?.[0] === "number" ? sub[5][0] : 21,
    endMinute: typeof sub[6]?.[0] === "number" ? sub[6][0] : 0,
  };
}

export function buildStandingRemindSetPayload(state: StandingRemindState): Uint8Array {
  const sub = concatBytes([
    pbFieldVarint(1, state.enabled ? 1 : 0),
    pbFieldVarint(2, state.notifyFlag ? 1 : 0),
    pbFieldVarint(3, state.startHour),
    pbFieldVarint(4, state.startMinute),
    pbFieldVarint(5, state.endHour),
    pbFieldVarint(6, state.endMinute),
    pbFieldBytes(7, new Uint8Array([1, 1, 1, 1, 1, 1, 1])),
  ]);
  return concatBytes([pbFieldVarint(1, OPERATE_SET), pbFieldBytes(2, sub)]);
}

// World Clock (0x001b) — wordtime.pb.dart
export interface WorldTimeItem {
  offsetMin: number;
  cityName: string;
}

export interface WorldTimeState {
  max: number;
  items: WorldTimeItem[];
}

export function decodeWorldTime(payload: Uint8Array): WorldTimeState {
  const p = pbDecode(payload) ?? {};
  const max = typeof p[2]?.[0] === "number" ? p[2][0] : 5;
  const items: WorldTimeItem[] = [];
  if (Array.isArray(p[3])) {
    for (const raw of p[3]) {
      if (!(raw instanceof Uint8Array)) continue;
      const sub = pbDecode(raw) ?? {};
      items.push({
        offsetMin: pbDecodeSignedInt32(sub[1]?.[0], 0),
        cityName: sub[2]?.[0] instanceof Uint8Array ? decodeAscii(sub[2][0]) : "City",
      });
    }
  }
  return { max, items };
}

export function buildWorldTimeSetPayload(items: WorldTimeItem[]): Uint8Array {
  const parts: Uint8Array[] = [pbFieldVarint(1, OPERATE_SET)];
  for (const it of items) {
    const sub = concatBytes([
      pbFieldSignedInt32(1, it.offsetMin),
      pbFieldString(2, it.cityName),
    ]);
    parts.push(pbFieldBytes(2, sub));
  }
  return concatBytes(parts);
}

// Watch Language (0x0004) — language.pb.dart
export const WATCH_LANGUAGES: { id: number; label: string }[] = [
  { id: 2, label: "English" },
  { id: 3, label: "German" },
  { id: 9, label: "French" },
  { id: 4, label: "Spanish" },
  { id: 5, label: "Italian" },
  { id: 8, label: "Portuguese" },
  { id: 26, label: "Turkish" },
  { id: 31, label: "Farsi" },
  { id: 30, label: "Arabic" },
  { id: 7, label: "Russian" },
  { id: 1, label: "Chinese" },
  { id: 6, label: "Japanese" },
  { id: 10, label: "Korean" },
  { id: 11, label: "Polish" },
  { id: 28, label: "Dutch" },
];

export interface WatchLanguageState {
  curLanguage: number;
}

export function decodeWatchLanguage(payload: Uint8Array): WatchLanguageState {
  const p = pbDecode(payload) ?? {};
  return {
    curLanguage: typeof p[2]?.[0] === "number" ? p[2][0] : 2,
  };
}

export function buildWatchLanguageSetPayload(langId: number): Uint8Array {
  return concatBytes([pbFieldVarint(1, OPERATE_SET), pbFieldVarint(2, langId)]);
}

// Frequent Contacts (0x001c) & Emergency SOS Contacts (0x001f)
export interface ContactItem {
  phone: string;
  name: string;
}

export interface ContactsState {
  max: number;
  items: ContactItem[];
}

export function decodeContacts(payload: Uint8Array): ContactsState {
  const p = pbDecode(payload) ?? {};
  const max = typeof p[2]?.[0] === "number" ? p[2][0] : 10;
  const items: ContactItem[] = [];
  if (Array.isArray(p[3])) {
    for (const raw of p[3]) {
      if (!(raw instanceof Uint8Array)) continue;
      const sub = pbDecode(raw) ?? {};
      items.push({
        phone: sub[1]?.[0] instanceof Uint8Array ? decodeAscii(sub[1][0]) : "",
        name: sub[2]?.[0] instanceof Uint8Array ? decodeAscii(sub[2][0]) : "",
      });
    }
  }
  return { max, items };
}

export function buildContactsSetPayload(items: ContactItem[]): Uint8Array {
  const parts: Uint8Array[] = [pbFieldVarint(1, OPERATE_SET)];
  for (const it of items) {
    const sub = concatBytes([
      pbFieldString(1, it.phone),
      pbFieldString(2, it.name),
    ]);
    parts.push(pbFieldBytes(2, sub));
  }
  return concatBytes(parts);
}

// Menstruation / Cycle Tracking (0x000f) — menstrual.pb.dart
export interface MenstruationState {
  enabled: boolean;
  periodLength: number;
  cycleLength: number;
  lastYear: number;
  lastMonth: number;
  lastDay: number;
  reminderSwitch: boolean;
}

export function decodeMenstruation(payload: Uint8Array): MenstruationState {
  const p = pbDecode(payload) ?? {};
  const sub = p[3]?.[0] instanceof Uint8Array ? pbDecode(p[3][0]) ?? {} : {};
  const now = new Date();
  return {
    enabled: Boolean(sub[1]?.[0]),
    periodLength: typeof sub[2]?.[0] === "number" ? sub[2][0] : 5,
    cycleLength: typeof sub[3]?.[0] === "number" ? sub[3][0] : 28,
    lastYear: typeof sub[4]?.[0] === "number" ? sub[4][0] : now.getFullYear(),
    lastMonth: typeof sub[5]?.[0] === "number" ? sub[5][0] : now.getMonth() + 1,
    lastDay: typeof sub[6]?.[0] === "number" ? sub[6][0] : now.getDate(),
    reminderSwitch: Boolean(p[6]?.[0]),
  };
}

export function buildMenstruationSetPayload(state: MenstruationState): Uint8Array {
  const sub = concatBytes([
    pbFieldVarint(1, state.enabled ? 1 : 0),
    pbFieldVarint(2, state.periodLength),
    pbFieldVarint(3, state.cycleLength),
    pbFieldVarint(4, state.lastYear),
    pbFieldVarint(5, state.lastMonth),
    pbFieldVarint(6, state.lastDay),
  ]);
  return concatBytes([
    pbFieldVarint(1, OPERATE_SET),
    pbFieldBytes(2, sub),
    pbFieldVarint(5, state.reminderSwitch ? 1 : 0),
  ]);
}

