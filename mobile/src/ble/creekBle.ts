/**
 * Real Android BLE client (react-native-ble-plx) with verified Sim Mode fallback
 * so the 3D companion app works both live with the Btalk 3 GPS and offline.
 */

import { Buffer } from "buffer";
import { PermissionsAndroid, Platform } from "react-native";
import { BleManager, Device, Subscription } from "react-native-ble-plx";
import {
  CREEK_RX_CHAR_UUID,
  CREEK_SERVICE_UUID,
  CREEK_TX_CHAR_UUID,
  CMD_DEVICE_INFO,
  CMD_FIND_PHONE,
  CMD_MESSAGE,
  CMD_MTU,
  CMD_SCREEN,
  CMD_TIME,
  CMD_WATCH_DIAL,
  CMD_WEATHER,
  CreekFrame,
  DeviceInfo,
  FrameReassembler,
  ScreenSettings,
  WatchDialsReply,
  buildDialSetPayload,
  buildFindWatchPayload,
  buildFrame,
  buildInquirePayload,
  buildNotifyPushPayload,
  buildScreenSetPayload,
  buildTimeSyncPayload,
  buildWeatherPushPayload,
  bytesToHex,
  decodeDeviceInfo,
  decodeScreenSettings,
  decodeWatchDials,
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
  batteryPct: 100,
  batteryMv: 4346,
  gnssModule: "UC6228CI",
  screen: "466×466",
  screenRadius: 233,
};

export const SIM_SCREEN: ScreenSettings = {
  level: 29,
  showInterval: 10,
  raiseWrist: true,
  aodSwitch: true,
};

export class CreekBleService {
  private manager: BleManager | null = null;
  private device: Device | null = null;
  private notifySub: Subscription | null = null;
  private reassembler = new FrameReassembler();
  private seq = 1;
  private simMode = true;
  private listeners = new Set<(entry: BleLogEntry) => void>();
  private pending = new Map<number, (frame: CreekFrame) => void>();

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
      decoded: enabled ? "Switched to SIM mode (verified Btalk 3 GPS profile)" : "Switched to LIVE BLE mode",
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

  async connect(targetMac: string = WATCH_DEFAULTS.mac): Promise<boolean> {
    const ok = await this.requestPermissions();
    if (!ok) {
      this.emit({
        dir: "SYS",
        cmdHex: "PERM",
        crcValid: null,
        hex: "",
        decoded: "Bluetooth permissions denied. Staying in SIM mode.",
      });
      return false;
    }

    const mgr = this.getManager();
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
          reject(new Error("Scan timeout (10s). Ensure watch is nearby & disconnected from FitBeing."));
        }, 10000);

        mgr.startDeviceScan(null, { allowDuplicates: false }, (err, dev) => {
          if (err) {
            clearTimeout(timer);
            mgr.stopDeviceScan();
            reject(err);
            return;
          }
          if (!dev) return;
          const matchMac = dev.id.toUpperCase() === targetMac.toUpperCase();
          const matchName = (dev.name ?? dev.localName ?? "").toLowerCase().includes("btalk");
          if (matchMac || matchName) {
            clearTimeout(timer);
            mgr.stopDeviceScan();
            resolve(dev);
          }
        });
      });

      const connected = await found.connect({ requestMTU: 247 });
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
          const resolver = this.pending.get(frame.cmdId) ?? this.pending.get(frame.cmdId & 0xff);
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
        decoded: `Connected live to ${connected.name ?? targetMac} (${connected.id})`,
      });
      return true;
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      this.emit({
        dir: "SYS",
        cmdHex: "ERR",
        crcValid: false,
        hex: "",
        decoded: msg,
      });
      return false;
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

  async pushWeather(curTemp = 22, maxTemp = 26, minTemp = 16, city = "Local"): Promise<void> {
    await this.sendRaw(CMD_WEATHER, buildWeatherPushPayload({ curTemp, maxTemp, minTemp, city }));
  }
}

export const creekBle = new CreekBleService();
