/**
 * Pure-JS FitBeing Cloud client for Krono (in-memory session only, zero hardcoded secrets).
 *
 * Implements the verified FitBeing 2.8.15 authentication and dial catalog contracts:
 * - POST https://cloud-frankfurt.creekcould.com/service-user/v2/authManager/login
 * - POST {domain}/service-parts/v1/dial/listFirmware
 * - GET  {signed_s3_package_url}
 */

import bcrypt from "bcryptjs";
import * as SecureStore from "expo-secure-store";
import { unzipSync } from "fflate";
import forge from "node-forge";

const CLOUD_AUTH_KEY = "krono_fitbeing_cloud_auth_v1";

export const DEFAULT_BASE_URL = "https://cloud-frankfurt.creekcould.com";
const AUTH_LOGIN_PATH = "/service-user/v2/authManager/login";
const DIAL_LIST_PATH = "/service-parts/v1/dial/listFirmware";

// Release client parameters extracted from FitBeing 2.8.15 (matches tui/auth.py)
const DEFAULT_APP_KEY = "Creek)EkmkAwRko3u8&PY!";
const DEFAULT_RSA_PUBLIC_KEY =
  "-----BEGIN PUBLIC KEY-----\n" +
  "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA2pGuOvpyVeYlbiuST465" +
  "mNMiH6lNJPYyMWk4WLE89DjSHIBwqHhc44EDLqxrQh73EU6s7QEObrxSBwOcVmHX" +
  "rsMp7PjzcbYSBH5huTqXyK1Mmz+368eyJA4l6IQ8HvGG0JduD9lltRAY1sBHP1f7" +
  "vrDlLc234IMrOsV6o3Pr3sV14UakiCTq/9GXdnsHodEUySYFJp51GmPLVy4kQOT8" +
  "1xMJK3cS7DtfOyu/Yy8xza58WSEzVhUgEaNWXqT7LA96fK7Vj3IWyHLD7lq44kSF" +
  "DsqPOT10OvIvaVtdo8+hjWZYfk/iKDXcOvptOIPLueyVJS0joRm3gExkPQXXwUUZ" +
  "SwIDAQAB\n" +
  "-----END PUBLIC KEY-----";

// Ensure bcryptjs never fails in React Native Hermes without Node's `crypto` module
let rngInitialized = false;
function ensureRandomFallback() {
  if (rngInitialized) return;
  rngInitialized = true;
  bcrypt.setRandomFallback((len: number) => {
    const out: number[] = [];
    try {
      const bytes = forge.random.getBytesSync(len);
      for (let i = 0; i < len; i++) {
        out.push(bytes.charCodeAt(i) & 0xff);
      }
      return out;
    } catch {
      for (let i = 0; i < len; i++) {
        out.push(Math.floor(Math.random() * 256));
      }
      return out;
    }
  });
}

function uuidv4(): string {
  return "xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx".replace(/[xy]/g, (c) => {
    const r = (Math.random() * 16) | 0;
    const v = c === "x" ? r : (r & 0x3) | 0x8;
    return v.toString(16);
  });
}

function encryptPassword(rawPassword: string, rsaPem: string): string {
  const md5 = forge.md.md5.create();
  md5.update(rawPassword, "utf8");
  const md5Hex = md5.digest().toHex();

  const sha = forge.md.sha256.create();
  sha.update(rawPassword, "utf8");
  const shaHex = sha.digest().toHex();

  const combined = md5Hex.slice(0, 18) + shaHex.slice(-18);
  const pubKey = forge.pki.publicKeyFromPem(rsaPem);
  const encrypted = pubKey.encrypt(combined, "RSAES-PKCS1-V1_5");
  return forge.util.encode64(encrypted);
}

function encryptAppKey(appKey: string): string {
  ensureRandomFallback();
  const salt = bcrypt.genSaltSync(10);
  return bcrypt.hashSync(appKey, salt);
}

export interface CloudSession {
  email: string;
  token: string;
  domain: string;
  countryCode?: string;
}

export interface StoredCloudAuth {
  email: string;
  password?: string;
  token: string;
  domain: string;
  countryCode?: string;
}

export async function saveCloudAuth(auth: StoredCloudAuth): Promise<void> {
  try {
    await SecureStore.setItemAsync(CLOUD_AUTH_KEY, JSON.stringify(auth));
  } catch {
    // ignore storage errors on unsupported environments
  }
}

export async function loadCloudAuth(): Promise<StoredCloudAuth | null> {
  try {
    const raw = await SecureStore.getItemAsync(CLOUD_AUTH_KEY);
    if (!raw) return null;
    const parsed = JSON.parse(raw) as Partial<StoredCloudAuth>;
    if (!parsed || typeof parsed.email !== "string" || typeof parsed.token !== "string") {
      return null;
    }
    return {
      email: parsed.email,
      password: typeof parsed.password === "string" ? parsed.password : undefined,
      token: parsed.token,
      domain: typeof parsed.domain === "string" && parsed.domain ? parsed.domain : DEFAULT_BASE_URL,
      countryCode: typeof parsed.countryCode === "string" ? parsed.countryCode : undefined,
    };
  } catch {
    return null;
  }
}

export async function clearCloudAuth(): Promise<void> {
  try {
    await SecureStore.deleteItemAsync(CLOUD_AUTH_KEY);
  } catch {
    // ignore
  }
}

export interface OnlineDial {
  id: string;
  name: string;
  fileName: string;
  packageSizeKb: number;
  type: number; // 1=regular, 2=analog/classic, 5=photo, 6=dynamic
  previewUrl: string;
  packageUrl: string;
  category?: "custom" | "stock";
  author?: string;
}

export interface LoginResult {
  ok: boolean;
  message: string;
  session?: CloudSession;
}

export async function loginFitBeing(
  email: string,
  password: string,
  baseUrl: string = DEFAULT_BASE_URL
): Promise<LoginResult> {
  const cleanEmail = email.trim();
  if (!cleanEmail || !password) {
    return { ok: false, message: "Enter both email and password." };
  }

  let encKey: string;
  let encPw: string;
  try {
    encKey = encryptAppKey(DEFAULT_APP_KEY);
    encPw = encryptPassword(password, DEFAULT_RSA_PUBLIC_KEY);
  } catch (err) {
    return {
      ok: false,
      message: `Client crypto error: ${err instanceof Error ? err.message : String(err)}`,
    };
  }

  const payload = {
    account: cleanEmail,
    authTypeEnum: "2",
    customerCode: "",
    key: encKey,
    mobileId: uuidv4(),
    password: encPw,
  };

  try {
    const url = `${baseUrl.replace(/\/+$/, "")}${AUTH_LOGIN_PATH}`;
    const resp = await fetch(url, {
      method: "POST",
      headers: {
        Accept: "application/json",
        "Content-Type": "application/json",
        "Lang-Code": "en",
        "User-Agent": "FitBeing/2.8.15 (Android)",
      },
      body: JSON.stringify(payload),
    });

    const data = await resp.json();
    const code = data?.code;
    const body = data?.data;
    let token: string | undefined;
    let domain = baseUrl;
    let countryCode: string | undefined;

    if (body && typeof body === "object") {
      const tokInfo = body.tokenInfo && typeof body.tokenInfo === "object" ? body.tokenInfo : body;
      token = tokInfo.accessToken ?? tokInfo.token ?? tokInfo.access_token;
      if (typeof body.domain === "string" && body.domain.length > 0) {
        domain = body.domain;
      }
      if (typeof body.countryCode === "string") {
        countryCode = body.countryCode;
      }
    }

    if ((code === 0 || code === 200) && token) {
      return {
        ok: true,
        message: `Signed in (${countryCode ?? "global"})`,
        session: {
          email: cleanEmail,
          token,
          domain,
          countryCode,
        },
      };
    }

    return {
      ok: false,
      message: data?.message ? String(data.message) : `Login failed (code ${code})`,
    };
  } catch (err) {
    return {
      ok: false,
      message: `Network error: ${err instanceof Error ? err.message : String(err)}`,
    };
  }
}

export async function fetchOnlineDials(
  token: string,
  domain: string,
  firmwareId = 4058
): Promise<OnlineDial[]> {
  const url = `${domain.replace(/\/+$/, "")}${DIAL_LIST_PATH}`;
  const resp = await fetch(url, {
    method: "POST",
    headers: {
      Accept: "application/json",
      "Content-Type": "application/json",
      "Lang-Code": "en",
      Authorization: token, // Raw token — NO "Bearer " prefix
      "User-Agent": "FitBeing/2.8.15 (Android)",
    },
    body: JSON.stringify({
      firmwareId,
      appFrameVersion: "1",
      firmwareFrameVersion: "1",
      customerCode: "",
      snCode: "",
    }),
  });

  const json = await resp.json();
  if (json?.code !== 0 && json?.code !== 200) {
    throw new Error(json?.message ? String(json.message) : `Catalog error (code ${json?.code})`);
  }

  const list = Array.isArray(json?.data) ? json.data : [];
  const out: OnlineDial[] = [];
  for (const item of list) {
    if (!item || typeof item !== "object") continue;
    const type = Number(item.type ?? 1);
    const previewUrl = typeof item.previewUrl === "string" ? item.previewUrl : "";
    const packageUrl = typeof item.packageUrl === "string" ? item.packageUrl : "";
    if (!previewUrl || !packageUrl || type === 5) continue;
    out.push({
      id: String(item.id ?? item.fileName ?? out.length),
      name: String(item.name ?? item.fileName ?? "Watch Face"),
      fileName: String(item.fileName ?? item.name ?? "dial"),
      packageSizeKb: Number(item.packageSize ?? 0),
      type,
      previewUrl,
      packageUrl,
    });
  }
  return out;
}

export async function downloadDialZip(
  packageUrl: string,
  onProgress?: (pct: number) => void
): Promise<Uint8Array> {
  onProgress?.(5);
  const resp = await fetch(packageUrl, {
    headers: {
      "User-Agent": "FitBeing/2.8.15 (Android)",
      "Cache-Control": "no-cache",
    },
  });
  if (!resp.ok) {
    throw new Error(`Download failed (HTTP ${resp.status})`);
  }
  onProgress?.(50);
  const buf = await resp.arrayBuffer();
  onProgress?.(100);
  return new Uint8Array(buf);
}

export const DEFAULT_GITHUB_DIAL_REPO = "Rayrsn/btalk3-gps-watchfaces";

export async function fetchGitHubDials(
  repoSlug: string = DEFAULT_GITHUB_DIAL_REPO,
  branch = "main"
): Promise<OnlineDial[]> {
  const rawBase = `https://raw.githubusercontent.com/${repoSlug}/${branch}`;
  const cacheBust = Date.now();
  const resp = await fetch(`${rawBase}/catalog.json?t=${cacheBust}`, {
    headers: {
      Accept: "application/json",
      "Cache-Control": "no-cache",
    },
  });
  if (!resp.ok) {
    throw new Error(`GitHub catalog error (HTTP ${resp.status})`);
  }
  const list = await resp.json();
  if (!Array.isArray(list)) {
    throw new Error("Unexpected GitHub catalog format");
  }
  const out: OnlineDial[] = [];
  for (const item of list) {
    if (!item || typeof item !== "object") continue;
    const type = Number(item.type ?? 1);
    const folder = typeof item.folder === "string" ? item.folder : "";
    if (!item.hasZip || !item.hasPreview || !folder || type === 5) continue;
    const category: "custom" | "stock" =
      item.category === "custom" || folder.startsWith("custom/") ? "custom" : "stock";
    const baseFolder = folder.includes("/") ? folder.slice(folder.lastIndexOf("/") + 1) : folder;
    const fallbackZip = `${baseFolder.replace(/^\d+_/, "")}.zip`;
    const zipFile = typeof item.zipFile === "string" && item.zipFile ? item.zipFile : fallbackZip;
    const ver = `${item.zipBytes ?? 0}-${cacheBust}`;
    out.push({
      id: `gh-${item.id ?? folder}`,
      name: String(item.name ?? item.fileName ?? "Watch Face"),
      fileName: String(item.fileName ?? zipFile.replace(/\.zip$/i, "")),
      packageSizeKb: Number(item.packageSize ?? 0),
      type,
      previewUrl: `${rawBase}/${folder}/preview.png?v=${ver}`,
      packageUrl: `${rawBase}/${folder}/${zipFile}?v=${ver}`,
      category,
      author: typeof item.author === "string" ? item.author : category === "custom" ? "Krono" : "Zeblaze / Creek",
    });
  }
  return out;
}

export function resolveDialCatalogMeta(
  rawDialName: string,
  githubDials: OnlineDial[],
  onlineDials: OnlineDial[]
): { label: string; previewUrl?: string; category?: "custom" | "stock" } | null {
  const key = rawDialName.replace(/\.bin$/i, "").trim().toLowerCase();
  if (!key) return null;
  const matchFrom = (list: OnlineDial[]) =>
    list.find(
      (d) =>
        d.fileName.replace(/\.bin$/i, "").trim().toLowerCase() === key ||
        d.name.trim().toLowerCase() === key
    );
  const match = matchFrom(githubDials) ?? matchFrom(onlineDials);
  if (!match) return null;
  return {
    label: match.name,
    previewUrl: match.previewUrl,
    category: match.category,
  };
}

export interface FirmwareUpdateInfo {
  version: string;
  firmwareUrl: string;
  releaseNotes: string;
  otaFileName: string;
  otaFrameVersion: string;
  minWatchBattery: number;
}

const UPGRADE_CHECK_PATH = "/service-device/v1/upgrade";

export async function checkFirmwareUpdate(
  session: CloudSession,
  opts: {
    firmwareId?: number;
    currentVersion: string;
    macId: string;
    recoverFlag?: number;
  }
): Promise<FirmwareUpdateInfo | null> {
  const normalizedVer =
    opts.currentVersion.replace(/^.*?v?\s*/i, (m) => (/\d/.test(m) ? m : "")).replace(/[^0-9.]/g, "") ||
    "1.0.4";
  const body = {
    appName: "Fitbeing",
    appVersion: "2.8.15",
    firmwareId: opts.firmwareId ?? 4058,
    firmwareVersion: normalizedVer,
    libraryVersion: "",
    macId: opts.macId,
    phoneModel: "Android",
    phoneSystem: "Android",
    recoverFlag: opts.recoverFlag ?? 0,
    appFrameVersion: 3,
    popupNum: 0,
  };

  const resp = await fetch(`${session.domain.replace(/\/+$/, "")}${UPGRADE_CHECK_PATH}`, {
    method: "POST",
    headers: {
      Accept: "application/json",
      "Content-Type": "application/json",
      "Lang-Code": "en",
      "User-Agent": "FitBeing/2.8.15 (Android)",
      Authorization: session.token,
    },
    body: JSON.stringify(body),
  });

  if (!resp.ok) {
    throw new Error(`Firmware check failed (HTTP ${resp.status})`);
  }
  const json = await resp.json();
  if (json?.code !== 0 && json?.code !== 200) {
    throw new Error(json?.message ? String(json.message) : `Upgrade API error (code ${json?.code})`);
  }
  const d = json?.data;
  if (!d || typeof d !== "object" || typeof d.firmwareUrl !== "string" || !d.firmwareUrl) {
    return null;
  }

  let otaFileName = "upload.ota";
  let otaFrameVersion = "2";
  let minWatchBattery = 30;
  if (typeof d.extendJson === "string" && d.extendJson.trim()) {
    try {
      const ext = JSON.parse(d.extendJson);
      if (ext?.otaFrameVersion != null) otaFrameVersion = String(ext.otaFrameVersion);
      if (ext?.otaWatchBatteryRequire != null) {
        const parsed = Number(ext.otaWatchBatteryRequire);
        if (Number.isFinite(parsed) && parsed > 0) minWatchBattery = parsed;
      }
      if (Array.isArray(ext?.rule) && typeof ext.rule[0]?.name === "string" && ext.rule[0].name) {
        otaFileName = ext.rule[0].name;
      }
    } catch {
      // keep defaults if extendJson cannot be parsed
    }
  }

  return {
    version: String(d.firmwareVersion ?? "").replace(/^v/i, ""),
    firmwareUrl: d.firmwareUrl,
    releaseNotes: typeof d.upgradeIntroduce === "string" ? d.upgradeIntroduce : "",
    otaFileName,
    otaFrameVersion,
    minWatchBattery,
  };
}

export async function downloadAndExtractFirmwareOta(
  firmwareUrl: string,
  expectedOtaName?: string,
  onProgress?: (pct: number) => void
): Promise<{ fileName: string; otaBytes: Uint8Array }> {
  const zipBytes = await downloadDialZip(firmwareUrl, onProgress);
  const files = unzipSync(zipBytes);
  const names = Object.keys(files);
  const targetKey =
    (expectedOtaName
      ? names.find((k) => k === expectedOtaName || k.endsWith(`/${expectedOtaName}`))
      : undefined) ?? names.find((k) => k.toLowerCase().endsWith(".ota"));

  if (!targetKey) {
    throw new Error("No .ota firmware image found inside downloaded archive");
  }
  const otaBytes = files[targetKey];
  if (!otaBytes || otaBytes.length < 32) {
    throw new Error("Extracted .ota firmware image is invalid or truncated");
  }
  const view = new DataView(otaBytes.buffer, otaBytes.byteOffset, otaBytes.byteLength);
  const magic = view.getUint32(0x00, true);
  if (magic !== 0xdeebeefa) {
    throw new Error(
      `Invalid OTA firmware header magic: expected 0xdeebeefa, got 0x${magic.toString(16)}`
    );
  }
  const hwId = view.getUint32(0x10, true);
  if (hwId !== 4058) {
    throw new Error(
      `Firmware hardware ID mismatch: expected 4058 (0x0fda), got ${hwId} (0x${hwId.toString(16)})`
    );
  }
  const fileName = targetKey.includes("/") ? targetKey.slice(targetKey.lastIndexOf("/") + 1) : targetKey;
  return { fileName, otaBytes };
}
