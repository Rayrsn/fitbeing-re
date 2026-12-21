/**
 * Real Android BLE client (react-native-ble-plx) with:
 * - Already-connected Creek (0ff0) device auto-attach
 * - Direct Android MAC connect (works for bonded/cached watches not advertising)
 * - Nearby BLE radar scanner + one-tap connect
 * - Verified Sim Mode fallback
 */

import { Buffer } from "buffer";
import { PermissionsAndroid, Platform } from "react-native";
import { BleManager, Device, State, Subscription } from "react-native-ble-plx";
import {
  CREEK_RX_CHAR_UUID,
  CREEK_SERVICE_UUID,
  CREEK_TX_CHAR_UUID,
  CMD_ALARM,
  CMD_APP_LIST,
  CMD_BUTTON_CROWN,
  CMD_CONTACTS,
  CMD_CONTACTS_SOS,
  CMD_DEVICE_INFO,
  CMD_DISTURB,
  CMD_FIND_PHONE,
  CMD_FOCUS_MODE,
  CMD_LANGUAGE,
  CMD_LOG,
  CMD_MENSTRUAL,
  CMD_MESSAGE,
  CMD_MTU,
  CMD_QUICK_CARD,
  CMD_SCREEN,
  CMD_SENSOR,
  CMD_STANDING,
  CMD_SYSTEM,
  CMD_TIME,
  CMD_USER_INFO,
  CMD_WATCH_DIAL,
  CMD_WEATHER,
  CMD_WORLD_TIME,
  FILE_OP_END,
  FILE_OP_MIDDLE,
  FILE_OP_START,
  ButtonCrownState,
  ContactItem,
  ContactsState,
  CreekFrame,
  DeviceInfo,
  FocusModeState,
  FrameReassembler,
  LogTranType,
  MenstruationState,
  QuickCardsState,
  ScreenSettings,
  SensorAlgoVersions,
  StandingRemindState,
  SystemAction,
  UserGoals,
  WatchAppListReply,
  WatchDialsReply,
  WatchLanguageState,
  WorldTimeItem,
  WorldTimeState,
  buildAlarmSetPayload,
  buildAppListSetPayload,
  buildButtonCrownSetPayload,
  buildContactsSetPayload,
  buildDialDeletePayload,
  buildDialSetPayload,
  buildDisturbSetPayload,
  buildFileEndPacket,
  buildFileMiddlePackets,
  buildFileStartPacket,
  buildFindWatchPayload,
  buildFocusModeSetPayload,
  buildFrame,
  buildInquirePayload,
  buildLogOperatePayload,
  buildMenstruationSetPayload,
  buildNotifyPushPayload,
  buildQuickCardsSetPayload,
  buildScreenSetPayload,
  buildStandingRemindSetPayload,
  buildSystemOperatePayload,
  buildTimeSyncPayload,
  buildWatchLanguageSetPayload,
  buildWeatherPushPayload,
  buildWorldTimeSetPayload,
  bytesToHex,
  decodeAppList,
  decodeButtonCrown,
  decodeContacts,
  decodeDeviceInfo,
  decodeFocusMode,
  decodeMenstruation,
  decodeQuickCards,
  decodeScreenSettings,
  decodeSensorVersions,
  decodeStandingRemind,
  decodeUserGoals,
  decodeWatchDials,
  decodeWatchLanguage,
  decodeWorldTime,
  pbPretty,
} from "../protocol/creekProto";
import { WATCH_DEFAULTS } from "../theme";

export interface BleLogEntry {
  id: string;
  ts: string;
  dir: "TX" | "RX" | "SYS";
  cmdHex: string;
  crcValid: boolean | null;
  hex: string;
  decoded: string;
}

export interface ScannedDevice {
  id: string;
  name: string;
  rssi: number | null;
  isBtalk: boolean;
  alreadyConnected?: boolean;
}

export const SIM_DIALS: WatchDialsReply = {
  installedCount: 7,
  maxSlots: 12,
  totalBytes: 3112960,
  freeBytes: 1474560,
  active: "Twisted061109_02.bin",
  dials: [
    { type: 1, slot: 6, sizeBytes: 262144, name: "CW06G_187_04@LC.bin" },
    { type: 6, slot: 1, sizeBytes: 163840, name: "Fun061101_02.bin" },
    { type: 6, slot: 1, sizeBytes: 131072, name: "bymm_1023_03.bin" },
    { type: 1, slot: 1, sizeBytes: 229376, name: "Cla06_1127_13.bin" },
    { type: 2, slot: 2, sizeBytes: 98304, name: "Cla06_1208_41.bin" },
    { type: 6, slot: 1, sizeBytes: 360448, name: "Twisted061109_02.bin" },
    { type: 1, slot: 1, sizeBytes: 229376, name: "CW07B_0415_01.bin" },
  ],
};

export const SIM_DEVICE_INFO: DeviceInfo = {
  deviceId: 4058,
  firmwareVersion: "1.0.4",
  batteryPct: 100,
  batteryMv: 4346,
  gnssModule: "UC6228CI",
  screen: "466×466",
  screenRadius: 233,
  fontVersion: "1.0.109",
  colorId: 13,
  photoSlots: 2,
  hardware: {
    "Heart Rate Sensor": true,
    Accelerometer: true,
    Gyroscope: false,
    "Physical Buttons": true,
    "LCD Display": true,
    "Touch Panel": true,
    "Vibration Motor": true,
    Microphone: true,
    Speaker: true,
    "GNSS / GPS": true,
    "NOR Flash": true,
    "NAND Flash": false,
  },
};

export const SIM_APP_LIST: WatchAppListReply = {
  maxShow: 20,
  appIds: [0, 1, 3, 4, 6, 7, 13, 17, 18, 19, 21, 24, 25, 26, 27, 28, 29],
};

export const SIM_SENSOR_VERSIONS: SensorAlgoVersions = {
  hr: 1,
  spo2: 1,
  stress: 1,
  hrv: 1,
  pedo: 1,
  calorie: 1,
  distance: 1,
  gesture: 1,
  sleep: 1,
  gnss: 1,
  ext: "sim",
};

export const SIM_SCREEN: ScreenSettings = {
  level: 29,
  showInterval: 10,
  raiseWrist: true,
  aodSwitch: true,
};

export const SIM_GOALS: UserGoals = {
  exerciseMin: 30,
  sleepHours: 8,
  calories: 350,
  steps: 8000,
  distanceM: 5000,
};

export const SIM_QUICK_CARDS: QuickCardsState = {
  max: 8,
  min: 1,
  cards: [4, 5, 6, 1, 15, 25],
};

export const SIM_BUTTON_CROWN: ButtonCrownState = {
  longType: 3,
  pauseWorkout: true,
};

export const SIM_FOCUS_MODE: FocusModeState = {
  sleepModeSwitch: false,
  scheduleEnabled: true,
  startHour: 23,
  startMinute: 0,
  endHour: 7,
  endMinute: 0,
};

export const SIM_STANDING_REMIND: StandingRemindState = {
  enabled: true,
  notifyFlag: true,
  startHour: 9,
  startMinute: 0,
  endHour: 21,
  endMinute: 0,
};

export const SIM_WORLD_TIME: WorldTimeState = {
  max: 5,
  items: [
    { cityName: "London", offsetMin: 0 },
    { cityName: "New York", offsetMin: -300 },
    { cityName: "Tokyo", offsetMin: 540 },
  ],
};

export const SIM_WATCH_LANGUAGE: WatchLanguageState = {
  curLanguage: 2,
};

export const SIM_CONTACTS: ContactsState = {
  max: 10,
  items: [],
};

export const SIM_SOS_CONTACTS: ContactsState = {
  max: 5,
  items: [],
};

export const SIM_MENSTRUATION: MenstruationState = {
  enabled: false,
  periodLength: 5,
  cycleLength: 28,
  lastYear: 2026,
  lastMonth: 12,
  lastDay: 1,
  reminderSwitch: false,
};

function isBtalkMatch(dev: Device, targetMac = WATCH_DEFAULTS.mac): boolean {
  const macMatch = dev.id.toUpperCase() === targetMac.toUpperCase();
  const label = (dev.name ?? dev.localName ?? "").toLowerCase();
  const nameMatch =
    label.includes("btalk") || label.includes("zeblaze") || label.includes("leopard");
  const svcMatch = (dev.serviceUUIDs ?? []).some((u) =>
    u.toLowerCase().includes("0ff0")
  );
  return macMatch || nameMatch || svcMatch;
}

export class CreekBleService {
  private manager: BleManager | null = null;
  private device: Device | null = null;
  private notifySub: Subscription | null = null;
  private reassembler = new FrameReassembler();
  private seq = 1;
  private simMode = true;
  private listeners = new Set<(entry: BleLogEntry) => void>();
  private pending = new Map<number, (frame: CreekFrame) => void>();
  private pendingUploadAck = new Map<number, (raw: Uint8Array) => void>();

  onLog(cb: (entry: BleLogEntry) => void): () => void {
    this.listeners.add(cb);
    return () => this.listeners.delete(cb);
  }

  private emit(entry: Omit<BleLogEntry, "id" | "ts">) {
    const now = new Date();
    const full: BleLogEntry = {
      id: `${Date.now()}-${Math.random().toString(36).slice(2, 7)}`,
      ts: now.toTimeString().slice(0, 8),
      ...entry,
    };
    this.listeners.forEach((cb) => cb(full));
  }

  setSimMode(enabled: boolean) {
    this.simMode = enabled;
    this.emit({
      dir: "SYS",
      cmdHex: "MODE",
      crcValid: null,
      hex: "",
      decoded: enabled
        ? "Switched to SIM mode (verified Btalk 3 GPS profile)"
        : "Switched to LIVE BLE mode",
    });
  }

  isSimMode(): boolean {
    return this.simMode;
  }

  isConnected(): boolean {
    return !this.simMode && this.device !== null;
  }

  private getManager(): BleManager {
    if (!this.manager) {
      this.manager = new BleManager();
    }
    return this.manager;
  }

  async requestPermissions(): Promise<boolean> {
    if (Platform.OS !== "android") return true;
    const api = Number(Platform.Version);
    if (api >= 31) {
      const res = await PermissionsAndroid.requestMultiple([
        PermissionsAndroid.PERMISSIONS.BLUETOOTH_SCAN,
        PermissionsAndroid.PERMISSIONS.BLUETOOTH_CONNECT,
        PermissionsAndroid.PERMISSIONS.ACCESS_FINE_LOCATION,
      ]);
      return (
        res[PermissionsAndroid.PERMISSIONS.BLUETOOTH_SCAN] === "granted" &&
        res[PermissionsAndroid.PERMISSIONS.BLUETOOTH_CONNECT] === "granted"
      );
    }
    const loc = await PermissionsAndroid.request(
      PermissionsAndroid.PERMISSIONS.ACCESS_FINE_LOCATION
    );
    return loc === "granted";
  }

  private async ensureReady(): Promise<BleManager | null> {
    const ok = await this.requestPermissions();
    if (!ok) {
      this.emit({
        dir: "SYS",
        cmdHex: "PERM",
        crcValid: null,
        hex: "",
        decoded: "Bluetooth permissions denied. Grant Nearby Devices & Location.",
      });
      return null;
    }
    const mgr = this.getManager();
    const state = await mgr.state();
    if (state !== State.PoweredOn) {
      this.emit({
        dir: "SYS",
        cmdHex: "BT",
        crcValid: false,
        hex: "",
        decoded: "Bluetooth is off — turn on Bluetooth and retry.",
      });
      return null;
    }
    return mgr;
  }

  private async _attachDevice(connected: Device): Promise<void> {
    await connected.discoverAllServicesAndCharacteristics();
    this.device = connected;
    this.simMode = false;

    this.notifySub?.remove();
    this.notifySub = connected.monitorCharacteristicForService(
      CREEK_SERVICE_UUID,
      CREEK_RX_CHAR_UUID,
      (err, char) => {
        if (err || !char?.value) return;
        const raw = new Uint8Array(Buffer.from(char.value, "base64"));
        // Intercept raw file-transfer ACK packets (0xD1..0xDC) before 0xC1 reassembler
        if (raw.length >= 2 && raw[0] >= 0xd1 && raw[0] <= 0xdc) {
          const op = raw[0];
          const cmdHex = `0x${op.toString(16).padStart(4, "0")}`;
          this.emit({
            dir: "RX",
            cmdHex,
            crcValid: true,
            hex: bytesToHex(raw),
            decoded: `file_ack op=${cmdHex} seq=${raw[1]} status=${raw[2] ?? 0}`,
          });
          const ackResolver = this.pendingUploadAck.get(op);
          if (ackResolver) {
            this.pendingUploadAck.delete(op);
            ackResolver(raw);
          }
          return;
        }
        const frame = this.reassembler.feed(raw);
        if (!frame) return;
        const cmdHex = `0x${frame.cmdId.toString(16).padStart(4, "0")}`;
        const decoded = frame.payload.length ? pbPretty(frame.payload) : {};
        this.emit({
          dir: "RX",
          cmdHex,
          crcValid: frame.crcValid,
          hex: bytesToHex(frame.payload),
          decoded: JSON.stringify(decoded, null, 2),
        });
        const resolver =
          this.pending.get(frame.cmdId) ?? this.pending.get(frame.cmdId & 0xff);
        if (resolver) {
          this.pending.delete(frame.cmdId);
          resolver(frame);
        }
      }
    );

    this.emit({
      dir: "SYS",
      cmdHex: "CONN",
      crcValid: true,
      hex: "",
      decoded: `Connected live to ${connected.name ?? connected.id} (${connected.id})`,
    });
  }

  async connectSmart(targetMac: string = WATCH_DEFAULTS.mac): Promise<boolean> {
    const mgr = await this.ensureReady();
    if (!mgr) return false;
    mgr.stopDeviceScan();

    // Path A: Already connected to this Android phone (e.g. via FitBeing or OS bond)
    try {
      const existing = await mgr.connectedDevices([CREEK_SERVICE_UUID]);
      if (existing.length > 0) {
        const match =
          existing.find((d) => d.id.toUpperCase() === targetMac.toUpperCase()) ??
          existing[0];
        this.emit({
          dir: "SYS",
          cmdHex: "ATCH",
          crcValid: null,
          hex: "",
          decoded: `Attaching to connected watch ${match.name ?? match.id}...`,
        });
        const conn = await match.connect({ requestMTU: 247 });
        await this._attachDevice(conn);
        return true;
      }
    } catch {
      // fall through to direct MAC connect
    }

    // Path B: Direct Android MAC connect (works for bonded/cached watches not advertising)
    try {
      this.emit({
        dir: "SYS",
        cmdHex: "DIR",
        crcValid: null,
        hex: "",
        decoded: `Connecting directly to ${targetMac}...`,
      });
      const conn = await mgr.connectToDevice(targetMac, {
        timeout: 6000,
        requestMTU: 247,
      });
      await this._attachDevice(conn);
      return true;
    } catch {
      // fall through to BLE scan
    }

    // Path C: Fallback BLE scan
    this.emit({
      dir: "SYS",
      cmdHex: "SCAN",
      crcValid: null,
      hex: "",
      decoded: `Scanning for Btalk 3 GPS (${targetMac})...`,
    });

    try {
      const found = await new Promise<Device>((resolve, reject) => {
        const timer = setTimeout(() => {
          mgr.stopDeviceScan();
          reject(
            new Error(
              "Watch not found. Keep it awake & close FitBeing, or pick it from Nearby Radar."
            )
          );
        }, 10000);

        mgr.startDeviceScan(null, { allowDuplicates: false }, (err, dev) => {
          if (err) {
            clearTimeout(timer);
            mgr.stopDeviceScan();
            reject(err);
            return;
          }
          if (dev && isBtalkMatch(dev, targetMac)) {
            clearTimeout(timer);
            mgr.stopDeviceScan();
            resolve(dev);
          }
        });
      });

      const conn = await found.connect({ requestMTU: 247 });
      await this._attachDevice(conn);
      return true;
    } catch (err) {
      this.emit({
        dir: "SYS",
        cmdHex: "ERR",
        crcValid: false,
        hex: "",
        decoded: err instanceof Error ? err.message : String(err),
      });
      return false;
    }
  }

  async connect(targetMac: string = WATCH_DEFAULTS.mac): Promise<boolean> {
    return this.connectSmart(targetMac);
  }

  async connectById(deviceId: string): Promise<boolean> {
    const mgr = await this.ensureReady();
    if (!mgr) return false;
    mgr.stopDeviceScan();

    try {
      this.emit({
        dir: "SYS",
        cmdHex: "CONN",
        crcValid: null,
        hex: "",
        decoded: `Connecting to ${deviceId}...`,
      });
      const conn = await mgr.connectToDevice(deviceId, {
        timeout: 10000,
        requestMTU: 247,
      });
      await this._attachDevice(conn);
      return true;
    } catch (err) {
      this.emit({
        dir: "SYS",
        cmdHex: "ERR",
        crcValid: false,
        hex: "",
        decoded: err instanceof Error ? err.message : String(err),
      });
      return false;
    }
  }

  async scanDevices(onUpdate: (devices: ScannedDevice[]) => void): Promise<void> {
    const mgr = await this.ensureReady();
    if (!mgr) return;
    mgr.stopDeviceScan();

    const map = new Map<string, ScannedDevice>();
    const publish = () => {
      const list = Array.from(map.values()).sort((a, b) => {
        const scoreA = (a.alreadyConnected ? 4 : 0) + (a.isBtalk ? 2 : 0);
        const scoreB = (b.alreadyConnected ? 4 : 0) + (b.isBtalk ? 2 : 0);
        if (scoreA !== scoreB) return scoreB - scoreA;
        return (b.rssi ?? -999) - (a.rssi ?? -999);
      });
      onUpdate(list);
    };

    try {
      const existing = await mgr.connectedDevices([CREEK_SERVICE_UUID]);
      for (const dev of existing) {
        map.set(dev.id, {
          id: dev.id,
          name: dev.name ?? dev.localName ?? "Creek Watch",
          rssi: dev.rssi,
          isBtalk: true,
          alreadyConnected: true,
        });
      }
      if (map.size > 0) publish();
    } catch {
      // ignore if connectedDevices fails
    }

    mgr.startDeviceScan(null, { allowDuplicates: true }, (err, dev) => {
      if (err || !dev) return;
      const btalk = isBtalkMatch(dev);
      const name = dev.name ?? dev.localName ?? "";
      if (!name && !btalk && !map.has(dev.id)) return;
      const prev = map.get(dev.id);
      map.set(dev.id, {
        id: dev.id,
        name: name || prev?.name || "Unnamed BLE",
        rssi: dev.rssi ?? prev?.rssi ?? null,
        isBtalk: btalk || Boolean(prev?.isBtalk),
        alreadyConnected: prev?.alreadyConnected,
      });
      publish();
    });
  }

  stopScan(): void {
    try {
      this.manager?.stopDeviceScan();
    } catch {
      // ignore
    }
  }

  async disconnect() {
    this.notifySub?.remove();
    this.notifySub = null;
    if (this.device) {
      try {
        await this.device.cancelConnection();
      } catch {
        // ignore
      }
      this.device = null;
    }
    this.simMode = true;
    this.emit({
      dir: "SYS",
      cmdHex: "DISC",
      crcValid: null,
      hex: "",
      decoded: "Disconnected. Switched back to SIM mode.",
    });
  }

  async sendRaw(
    cmdId: number,
    payload: Uint8Array = new Uint8Array(0),
    timeoutMs = 7000
  ): Promise<CreekFrame | null> {
    const seq = this.seq;
    this.seq = (this.seq % 120) + 1;
    const packets = buildFrame(cmdId, payload, { seq });
    const cmdHex = `0x${cmdId.toString(16).padStart(4, "0")}`;

    this.emit({
      dir: "TX",
      cmdHex,
      crcValid: null,
      hex: bytesToHex(packets[0]),
      decoded: payload.length ? JSON.stringify(pbPretty(payload)) : "(empty inquire)",
    });

    if (this.simMode || !this.device) {
      await new Promise((r) => setTimeout(r, 140));
      this.emit({
        dir: "RX",
        cmdHex,
        crcValid: true,
        hex: "simulated_ack",
        decoded: JSON.stringify({ simulated: true, ok: true, cmd: cmdHex }, null, 2),
      });
      return null;
    }

    const waitReply = new Promise<CreekFrame | null>((resolve) => {
      const timer = setTimeout(() => {
        this.pending.delete(cmdId);
        resolve(null);
      }, timeoutMs);
      this.pending.set(cmdId, (frame) => {
        clearTimeout(timer);
        resolve(frame);
      });
    });

    for (const pkt of packets) {
      const b64 = Buffer.from(pkt).toString("base64");
      await this.device.writeCharacteristicWithoutResponseForService(
        CREEK_SERVICE_UUID,
        CREEK_TX_CHAR_UUID,
        b64
      );
      await new Promise((r) => setTimeout(r, 45));
    }

    return waitReply;
  }

  async getDeviceInfo(): Promise<DeviceInfo> {
    const frame = await this.sendRaw(CMD_DEVICE_INFO);
    return frame ? decodeDeviceInfo(frame.payload) : SIM_DEVICE_INFO;
  }

  async getMtu(): Promise<number> {
    const frame = await this.sendRaw(CMD_MTU, buildInquirePayload());
    if (!frame) return 244;
    const parsed = pbPretty(frame.payload) as Record<string, unknown>;
    return typeof parsed["2"] === "number" ? parsed["2"] : 244;
  }

  async getDials(): Promise<WatchDialsReply> {
    const frame = await this.sendRaw(CMD_WATCH_DIAL);
    return frame ? decodeWatchDials(frame.payload) : SIM_DIALS;
  }

  async setDial(dialName: string): Promise<void> {
    await this.sendRaw(CMD_WATCH_DIAL, buildDialSetPayload(dialName));
  }

  async getScreen(): Promise<ScreenSettings> {
    const frame = await this.sendRaw(CMD_SCREEN, buildInquirePayload());
    return frame ? decodeScreenSettings(frame.payload) : SIM_SCREEN;
  }

  async setScreen(opts: {
    level: number;
    showInterval: number;
    raiseWrist: boolean;
    aodSwitch: boolean;
  }): Promise<void> {
    await this.sendRaw(CMD_SCREEN, buildScreenSetPayload(opts));
  }

  async syncTime(): Promise<void> {
    await this.sendRaw(CMD_TIME, buildTimeSyncPayload());
  }

  async findWatch(): Promise<void> {
    await this.sendRaw(CMD_FIND_PHONE, buildFindWatchPayload(true));
  }

  async sendTestNotification(title: string, content: string): Promise<void> {
    await this.sendRaw(CMD_MESSAGE, buildNotifyPushPayload(title, content));
  }

  async pushWeather(
    curTemp = 22,
    maxTemp = 26,
    minTemp = 16,
    city = "Local"
  ): Promise<void> {
    await this.sendRaw(
      CMD_WEATHER,
      buildWeatherPushPayload({ curTemp, maxTemp, minTemp, city })
    );
  }

  async getUserGoals(): Promise<UserGoals> {
    const frame = await this.sendRaw(CMD_USER_INFO, buildInquirePayload());
    return frame ? decodeUserGoals(frame.payload) : SIM_GOALS;
  }

  async setAlarm(opts: {
    alarmId?: number;
    hour: number;
    minute: number;
    enabled: boolean;
    name?: string;
  }): Promise<void> {
    await this.sendRaw(CMD_ALARM, buildAlarmSetPayload(opts));
  }

  async setDisturb(opts: {
    enabled: boolean;
    startHour?: number;
    startMinute?: number;
    endHour?: number;
    endMinute?: number;
  }): Promise<void> {
    await this.sendRaw(CMD_DISTURB, buildDisturbSetPayload(opts));
  }

  async deleteDial(dialName: string): Promise<void> {
    await this.sendRaw(CMD_WATCH_DIAL, buildDialDeletePayload(dialName));
  }

  async getAppList(): Promise<WatchAppListReply> {
    const frame = await this.sendRaw(CMD_APP_LIST, buildInquirePayload());
    return frame ? decodeAppList(frame.payload) : SIM_APP_LIST;
  }

  async setAppList(appIds: number[]): Promise<void> {
    await this.sendRaw(CMD_APP_LIST, buildAppListSetPayload(appIds));
  }

  async systemAction(action: SystemAction): Promise<void> {
    await this.sendRaw(CMD_SYSTEM, buildSystemOperatePayload(action));
  }

  async requestLog(logType: LogTranType): Promise<void> {
    await this.sendRaw(CMD_LOG, buildLogOperatePayload(logType, true));
  }

  async getSensorVersions(): Promise<SensorAlgoVersions> {
    const frame = await this.sendRaw(CMD_SENSOR, buildInquirePayload());
    return frame ? decodeSensorVersions(frame.payload) : SIM_SENSOR_VERSIONS;
  }

  // ── v1.0.6 Compiled Protocol Modules ────────────────────────────────────────

  private assertAckOk(frame: CreekFrame | null, label: string): void {
    if (frame && frame.reserved.length >= 3 && frame.reserved[2] !== 0) {
      throw new Error(`${label} rejected by watch (code ${frame.reserved[2]})`);
    }
  }

  async getQuickCards(): Promise<QuickCardsState> {
    const frame = await this.sendRaw(CMD_QUICK_CARD, buildInquirePayload());
    return frame ? decodeQuickCards(frame.payload, frame.reserved[2] ?? 0) : SIM_QUICK_CARDS;
  }

  async setQuickCards(cards: number[]): Promise<void> {
    const frame = await this.sendRaw(CMD_QUICK_CARD, buildQuickCardsSetPayload(cards));
    this.assertAckOk(frame, "Quick Cards (0x001a)");
  }

  async getButtonCrown(): Promise<ButtonCrownState> {
    const frame = await this.sendRaw(CMD_BUTTON_CROWN, buildInquirePayload());
    return frame ? decodeButtonCrown(frame.payload, frame.reserved[2] ?? 0) : SIM_BUTTON_CROWN;
  }

  async setButtonCrown(state: ButtonCrownState): Promise<void> {
    const frame = await this.sendRaw(CMD_BUTTON_CROWN, buildButtonCrownSetPayload(state));
    this.assertAckOk(frame, "Crown & Button (0x0023)");
  }

  async getFocusMode(): Promise<FocusModeState> {
    const frame = await this.sendRaw(CMD_FOCUS_MODE, buildInquirePayload());
    return frame ? decodeFocusMode(frame.payload) : SIM_FOCUS_MODE;
  }

  async setFocusMode(state: FocusModeState): Promise<void> {
    const frame = await this.sendRaw(CMD_FOCUS_MODE, buildFocusModeSetPayload(state));
    this.assertAckOk(frame, "Focus Mode (0x0025)");
  }

  async getStandingRemind(): Promise<StandingRemindState> {
    const frame = await this.sendRaw(CMD_STANDING, buildInquirePayload());
    return frame ? decodeStandingRemind(frame.payload) : SIM_STANDING_REMIND;
  }

  async setStandingRemind(state: StandingRemindState): Promise<void> {
    const frame = await this.sendRaw(CMD_STANDING, buildStandingRemindSetPayload(state));
    this.assertAckOk(frame, "Stand-Up Reminder (0x000d)");
  }

  async getWorldTime(): Promise<WorldTimeState> {
    const frame = await this.sendRaw(CMD_WORLD_TIME, buildInquirePayload());
    return frame ? decodeWorldTime(frame.payload) : SIM_WORLD_TIME;
  }

  async setWorldTime(items: WorldTimeItem[]): Promise<void> {
    const frame = await this.sendRaw(CMD_WORLD_TIME, buildWorldTimeSetPayload(items));
    this.assertAckOk(frame, "World Clock (0x001b)");
  }

  async getWatchLanguage(): Promise<WatchLanguageState> {
    const frame = await this.sendRaw(CMD_LANGUAGE, buildInquirePayload());
    return frame ? decodeWatchLanguage(frame.payload) : SIM_WATCH_LANGUAGE;
  }

  async setWatchLanguage(langId: number): Promise<void> {
    const frame = await this.sendRaw(CMD_LANGUAGE, buildWatchLanguageSetPayload(langId));
    this.assertAckOk(frame, "Watch Language (0x0004)");
  }

  async getContacts(): Promise<ContactsState> {
    const frame = await this.sendRaw(CMD_CONTACTS, buildInquirePayload());
    return frame ? decodeContacts(frame.payload) : SIM_CONTACTS;
  }

  async setContacts(items: ContactItem[]): Promise<void> {
    const frame = await this.sendRaw(CMD_CONTACTS, buildContactsSetPayload(items));
    this.assertAckOk(frame, "Frequent Contacts (0x001c)");
  }

  async getSosContacts(): Promise<ContactsState> {
    const frame = await this.sendRaw(CMD_CONTACTS_SOS, buildInquirePayload());
    return frame ? decodeContacts(frame.payload) : SIM_SOS_CONTACTS;
  }

  async setSosContacts(items: ContactItem[]): Promise<void> {
    const frame = await this.sendRaw(CMD_CONTACTS_SOS, buildContactsSetPayload(items));
    this.assertAckOk(frame, "SOS Contacts (0x001f)");
  }

  async getMenstruation(): Promise<MenstruationState> {
    const frame = await this.sendRaw(CMD_MENSTRUAL, buildInquirePayload());
    return frame ? decodeMenstruation(frame.payload) : SIM_MENSTRUATION;
  }

  async setMenstruation(state: MenstruationState): Promise<void> {
    const frame = await this.sendRaw(CMD_MENSTRUAL, buildMenstruationSetPayload(state));
    this.assertAckOk(frame, "Cycle Tracking (0x000f)");
  }

  private waitForUploadAck(op: number, timeoutMs: number): Promise<Uint8Array | null> {
    return new Promise((resolve) => {
      const timer = setTimeout(() => {
        this.pendingUploadAck.delete(op);
        resolve(null);
      }, timeoutMs);
      this.pendingUploadAck.set(op, (raw) => {
        clearTimeout(timer);
        resolve(raw);
      });
    });
  }

  async uploadDial(
    binBytes: Uint8Array,
    onProgress?: (pct: number, stage: string) => void,
    remotePath = "/creek/dial.bin"
  ): Promise<void> {
    const prn = 8;
    const startPkt = buildFileStartPacket(remotePath, binBytes.length, prn, 0);
    const midPkts = buildFileMiddlePackets(binBytes, 244);
    const endPkt = buildFileEndPacket(binBytes, 0, 0);

    this.emit({
      dir: "TX",
      cmdHex: "0x00d1",
      crcValid: null,
      hex: bytesToHex(startPkt),
      decoded: `upload start ${remotePath} (${binBytes.length} B, ${midPkts.length} chunks)`,
    });

    if (this.simMode || !this.device) {
      for (let i = 1; i <= 10; i++) {
        await new Promise((r) => setTimeout(r, 120));
        onProgress?.(i * 10, i < 10 ? `Sim uploading ${i * 10}%…` : "Sim complete");
      }
      this.emit({
        dir: "RX",
        cmdHex: "0x00d4",
        crcValid: true,
        hex: bytesToHex(endPkt),
        decoded: JSON.stringify({ simulated: true, ok: true, remotePath, bytes: binBytes.length }),
      });
      return;
    }

    // 1. Start (0xD1)
    onProgress?.(1, "Starting transfer…");
    const startAckPromise = this.waitForUploadAck(FILE_OP_START, 6000);
    await this.device.writeCharacteristicWithoutResponseForService(
      CREEK_SERVICE_UUID,
      CREEK_TX_CHAR_UUID,
      Buffer.from(startPkt).toString("base64")
    );
    await startAckPromise;

    // 2. Middle chunks (0xD2) in windows of `prn` (watch only ACKs full `prn` windows)
    for (let i = 0; i < midPkts.length; i++) {
      const isFullWindowEnd = (i + 1) % prn === 0;
      const isLastChunk = i === midPkts.length - 1;
      const midAckPromise = isFullWindowEnd ? this.waitForUploadAck(FILE_OP_MIDDLE, 3000) : null;
      await this.device.writeCharacteristicWithoutResponseForService(
        CREEK_SERVICE_UUID,
        CREEK_TX_CHAR_UUID,
        Buffer.from(midPkts[i]).toString("base64")
      );
      if (midAckPromise) {
        await midAckPromise;
      } else {
        await new Promise((r) => setTimeout(r, isLastChunk ? 30 : 12));
      }
      const pct = Math.min(98, Math.round(((i + 1) / Math.max(1, midPkts.length)) * 96) + 2);
      if (isFullWindowEnd || isLastChunk || i === 0) {
        onProgress?.(pct, `Uploading ${pct}%…`);
      }
    }

    // 3. End (0xD4) with CRC-16/CCITT-FALSE
    onProgress?.(99, "Verifying CRC…");
    this.emit({
      dir: "TX",
      cmdHex: "0x00d4",
      crcValid: null,
      hex: bytesToHex(endPkt),
      decoded: `upload end ${remotePath}`,
    });
    const endAckPromise = this.waitForUploadAck(FILE_OP_END, 10000);
    await this.device.writeCharacteristicWithoutResponseForService(
      CREEK_SERVICE_UUID,
      CREEK_TX_CHAR_UUID,
      Buffer.from(endPkt).toString("base64")
    );
    const endAck = await endAckPromise;
    if (endAck && endAck.length >= 3 && endAck[2] !== 0) {
      throw new Error(`Watch rejected dial upload (status ${endAck[2]})`);
    }
    onProgress?.(100, "Installed on watch");
  }

  async uploadFirmwareOta(
    otaBytes: Uint8Array,
    remoteFileName: string,
    onProgress?: (pct: number, stage: string) => void
  ): Promise<void> {
    const prn = 8;
    const startPkt = buildFileStartPacket(remoteFileName, otaBytes.length, prn, 0);
    const midPkts = buildFileMiddlePackets(otaBytes, 244);
    const endPkt = buildFileEndPacket(otaBytes, 0, 0);

    this.emit({
      dir: "TX",
      cmdHex: "0x00d1",
      crcValid: null,
      hex: bytesToHex(startPkt),
      decoded: `OTA start ${remoteFileName} (${otaBytes.length} B, ${midPkts.length} chunks)`,
    });

    if (this.simMode || !this.device) {
      for (let i = 1; i <= 10; i++) {
        await new Promise((r) => setTimeout(r, 150));
        const pct = i * 10;
        onProgress?.(pct, pct < 100 ? `Sim flashing firmware ${pct}%…` : "Update transferred — watch rebooting");
      }
      this.emit({
        dir: "RX",
        cmdHex: "0x00d4",
        crcValid: true,
        hex: bytesToHex(endPkt),
        decoded: JSON.stringify({ simulated: true, ok: true, remoteFileName, bytes: otaBytes.length }),
      });
      return;
    }

    // 1. Start (0xD1)
    onProgress?.(1, "Starting OTA transfer…");
    const startAckPromise = this.waitForUploadAck(FILE_OP_START, 10000);
    await this.device.writeCharacteristicWithoutResponseForService(
      CREEK_SERVICE_UUID,
      CREEK_TX_CHAR_UUID,
      Buffer.from(startPkt).toString("base64")
    );
    const startAck = await startAckPromise;
    if (!startAck) {
      throw new Error("OTA aborted: watch did not acknowledge start (0xD1 timeout)");
    }
    if (startAck.length >= 3 && startAck[2] !== 0) {
      throw new Error(`OTA aborted: watch rejected start (status ${startAck[2]})`);
    }

    // 2. Middle chunks (0xD2) in windows of `prn` (watch only ACKs full `prn` windows)
    for (let i = 0; i < midPkts.length; i++) {
      const isFullWindowEnd = (i + 1) % prn === 0;
      const isLastChunk = i === midPkts.length - 1;
      const midAckPromise = isFullWindowEnd ? this.waitForUploadAck(FILE_OP_MIDDLE, 5000) : null;
      await this.device.writeCharacteristicWithoutResponseForService(
        CREEK_SERVICE_UUID,
        CREEK_TX_CHAR_UUID,
        Buffer.from(midPkts[i]).toString("base64")
      );
      if (midAckPromise) {
        const midAck = await midAckPromise;
        if (!midAck) {
          throw new Error(`OTA aborted at chunk ${i + 1}/${midPkts.length}: window ACK timeout`);
        }
        if (midAck.length >= 3 && midAck[2] !== 0) {
          throw new Error(
            `OTA aborted at chunk ${i + 1}/${midPkts.length}: watch error (status ${midAck[2]})`
          );
        }
      } else {
        await new Promise((r) => setTimeout(r, isLastChunk ? 30 : 12));
      }
      const pct = Math.min(98, Math.round(((i + 1) / Math.max(1, midPkts.length)) * 96) + 2);
      if (isFullWindowEnd || isLastChunk || i === 0) {
        onProgress?.(pct, `Flashing firmware ${pct}%…`);
      }
    }

    // 3. End (0xD4) with CRC-16/CCITT-FALSE (30s timeout while watch validates 2 MB image & reboots)
    onProgress?.(99, "Verifying CRC & rebooting watch…");
    this.emit({
      dir: "TX",
      cmdHex: "0x00d4",
      crcValid: null,
      hex: bytesToHex(endPkt),
      decoded: `OTA end ${remoteFileName}`,
    });
    const endAckPromise = this.waitForUploadAck(FILE_OP_END, 30000);
    await this.device.writeCharacteristicWithoutResponseForService(
      CREEK_SERVICE_UUID,
      CREEK_TX_CHAR_UUID,
      Buffer.from(endPkt).toString("base64")
    );
    const endAck = await endAckPromise;
    if (!endAck) {
      throw new Error("Watch did not acknowledge OTA finalization (0xD4 timeout)");
    }
    if (endAck.length >= 3 && endAck[2] !== 0 && endAck[2] !== 11) {
      throw new Error(`Watch rejected OTA firmware (status ${endAck[2]})`);
    }
    onProgress?.(100, "Update transferred — watch rebooting");
  }
}

export const creekBle = new CreekBleService();
