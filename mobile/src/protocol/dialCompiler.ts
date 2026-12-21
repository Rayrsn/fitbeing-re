/**
 * Pure TypeScript compiler: FitBeing dial .zip -> Actions ATS3085S dial.bin
 *
 * Ports `DialTool::encode`, `ImageTool::encodeRGB565`, `ImageTool::encodeARGB8888`,
 * `ImageTool::_encodeImageHeader`, and `CrcCheck::calculateUint8List` recovered from
 * FitBeing 2.8.15. Zero native dependencies required.
 */

import { unzipSync } from "fflate";
import UPNG from "upng-js";

const DIAL_MAGIC = [0x21, 0x43, 0xa5, 0x5a];

const IMG_CF_RGB565 = 0x04;
const IMG_CF_RGB888 = 0x0c;
const IMG_CF_ARGB8888 = 0x18;

const COMPRESSION_NONE = 0;
const COMPRESSION_LZ4 = 4;

// ── IEEE CRC-32 (matches CrcCheck::calculateUint8List) ────────────────────────

const CRC32_TABLE = new Uint32Array(256);
for (let i = 0; i < 256; i++) {
  let c = i;
  for (let k = 0; k < 8; k++) {
    c = c & 1 ? 0xedb88320 ^ (c >>> 1) : c >>> 1;
  }
  CRC32_TABLE[i] = c >>> 0;
}

export function crc32Ieee(data: Uint8Array): number {
  let crc = 0xffffffff;
  for (let i = 0; i < data.length; i++) {
    crc = CRC32_TABLE[(crc ^ data[i]) & 0xff] ^ (crc >>> 8);
  }
  return (crc ^ 0xffffffff) >>> 0;
}

// ── Pure-JS raw LZ4 block compressor (matches LZ4_compress_default) ───────────

export function lz4CompressBlock(src: Uint8Array): Uint8Array {
  const srcLen = src.length;
  if (srcLen === 0) return new Uint8Array(0);

  const HASH_LOG = 12;
  const HASH_SIZE = 1 << HASH_LOG;
  const hashTable = new Int32Array(HASH_SIZE);
  hashTable.fill(-1);

  const maxOut = srcLen + Math.ceil(srcLen / 255) + 16;
  const out = new Uint8Array(maxOut);

  const writeLen = (len: number, pos: number): number => {
    while (len >= 255) {
      out[pos++] = 255;
      len -= 255;
    }
    out[pos++] = len;
    return pos;
  };

  const hash4 = (idx: number): number => {
    const v =
      (src[idx] |
        (src[idx + 1] << 8) |
        (src[idx + 2] << 16) |
        (src[idx + 3] << 24)) >>>
      0;
    return (Math.imul(v, 2654435761) >>> (32 - HASH_LOG)) & (HASH_SIZE - 1);
  };

  let op = 0;
  let ip = 0;
  let anchor = 0;
  const matchLimit = srcLen - 5;
  const mfLimit = srcLen - 12;

  while (ip <= mfLimit) {
    const h = hash4(ip);
    const ref = hashTable[h];
    hashTable[h] = ip;

    if (
      ref < 0 ||
      ip - ref > 65535 ||
      src[ref] !== src[ip] ||
      src[ref + 1] !== src[ip + 1] ||
      src[ref + 2] !== src[ip + 2] ||
      src[ref + 3] !== src[ip + 3]
    ) {
      ip++;
      continue;
    }

    // Found a 4-byte match
    const litLen = ip - anchor;
    const tokenPos = op++;
    let token = litLen < 15 ? litLen << 4 : 0xf0;
    if (litLen >= 15) {
      op = writeLen(litLen - 15, op);
    }
    for (let i = 0; i < litLen; i++) {
      out[op++] = src[anchor + i];
    }

    // Write match offset (LE uint16)
    const offset = ip - ref;
    out[op++] = offset & 0xff;
    out[op++] = (offset >> 8) & 0xff;

    // Extend match
    let matchPos = ip + 4;
    let refPos = ref + 4;
    while (matchPos < matchLimit && src[refPos] === src[matchPos]) {
      matchPos++;
      refPos++;
    }
    const matchLen = matchPos - ip - 4;
    if (matchLen >= 15) {
      token |= 0x0f;
      op = writeLen(matchLen - 15, op);
    } else {
      token |= matchLen;
    }
    out[tokenPos] = token;

    ip = matchPos;
    anchor = ip;
  }

  // Last literals
  const lastLit = srcLen - anchor;
  if (lastLit >= 15) {
    out[op++] = 0xf0;
    op = writeLen(lastLit - 15, op);
  } else {
    out[op++] = lastLit << 4;
  }
  for (let i = 0; i < lastLit; i++) {
    out[op++] = src[anchor + i];
  }

  return out.subarray(0, op);
}

// ── Byte helpers ──────────────────────────────────────────────────────────────

function align4(len: number): number {
  const rem = len & 3;
  return rem === 0 ? len : len + (4 - rem);
}

function pad4(bytes: Uint8Array): Uint8Array {
  const target = align4(bytes.length);
  if (target === bytes.length) return bytes;
  const out = new Uint8Array(target);
  out.set(bytes, 0);
  return out;
}

function char30(str: string): Uint8Array {
  const out = new Uint8Array(30);
  const enc = encodeUtf8(str);
  out.set(enc.subarray(0, 30), 0);
  return out;
}

function encodeUtf8(str: string): Uint8Array {
  const out: number[] = [];
  for (let i = 0; i < str.length; i++) {
    const c = str.charCodeAt(i);
    if (c < 0x80) out.push(c);
    else if (c < 0x800) out.push(0xc0 | (c >> 6), 0x80 | (c & 0x3f));
    else out.push(0xe0 | (c >> 12), 0x80 | ((c >> 6) & 0x3f), 0x80 | (c & 0x3f));
  }
  return new Uint8Array(out);
}

function u16Le(v: number): Uint8Array {
  return new Uint8Array([v & 0xff, (v >>> 8) & 0xff]);
}

function u32Le(v: number): Uint8Array {
  return new Uint8Array([v & 0xff, (v >>> 8) & 0xff, (v >>> 16) & 0xff, (v >>> 24) & 0xff]);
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

function basename(path: string): string {
  const idx = path.lastIndexOf("/");
  return idx >= 0 ? path.slice(idx + 1) : path;
}

// ── Image Decoders (PNG via UPNG + uncompressed 24/32-bit BMP) ────────────────

export interface DecodedImage {
  width: number;
  height: number;
  rgba: Uint8Array;
}

export function decodeBmp(bytes: Uint8Array): DecodedImage {
  if (bytes.length < 54 || bytes[0] !== 0x42 || bytes[1] !== 0x4d) {
    throw new Error("Invalid BMP header");
  }
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const pixelOffset = view.getUint32(10, true);
  const width = view.getInt32(18, true);
  const rawHeight = view.getInt32(22, true);
  const height = Math.abs(rawHeight);
  const topDown = rawHeight < 0;
  const bpp = view.getUint16(28, true);
  const compression = view.getUint32(30, true);

  if (compression !== 0 && compression !== 3) {
    throw new Error(`Unsupported BMP compression: ${compression}`);
  }
  if (bpp !== 24 && bpp !== 32 && bpp !== 16) {
    throw new Error(`Unsupported BMP bit depth: ${bpp}`);
  }

  const rgba = new Uint8Array(width * height * 4);
  const bytesPerPixel = bpp >> 3;
  const rowStride = Math.floor((bpp * width + 31) / 32) * 4;

  for (let y = 0; y < height; y++) {
    const srcRow = topDown ? y : height - 1 - y;
    const rowStart = pixelOffset + srcRow * rowStride;
    for (let x = 0; x < width; x++) {
      const si = rowStart + x * bytesPerPixel;
      const di = (y * width + x) * 4;
      if (bpp === 24) {
        rgba[di] = bytes[si + 2];
        rgba[di + 1] = bytes[si + 1];
        rgba[di + 2] = bytes[si];
        rgba[di + 3] = 255;
      } else if (bpp === 32) {
        rgba[di] = bytes[si + 2];
        rgba[di + 1] = bytes[si + 1];
        rgba[di + 2] = bytes[si];
        rgba[di + 3] = bytes[si + 3];
      } else {
        // 16-bit RGB565
        const px = view.getUint16(si, true);
        rgba[di] = ((px >> 11) & 0x1f) << 3;
        rgba[di + 1] = ((px >> 5) & 0x3f) << 2;
        rgba[di + 2] = (px & 0x1f) << 3;
        rgba[di + 3] = 255;
      }
    }
  }
  return { width, height, rgba };
}

function decodeImage(name: string, bytes: Uint8Array): DecodedImage {
  const lower = name.toLowerCase();
  if (lower.endsWith(".bmp")) {
    return decodeBmp(bytes);
  }
  if (lower.endsWith(".png")) {
    const copy = bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer;
    const img = UPNG.decode(copy);
    const frames = UPNG.toRGBA8(img);
    if (!frames || frames.length === 0) {
      throw new Error(`PNG decode returned empty frames for ${name}`);
    }
    return {
      width: img.width,
      height: img.height,
      rgba: new Uint8Array(frames[0]),
    };
  }
  throw new Error(`Unsupported watch face image format: ${name}`);
}

export function encodeWatchImage(
  name: string,
  bytes: Uint8Array,
  compressLz4: boolean
): Uint8Array {
  const img = decodeImage(name, bytes);
  const pixelCount = img.width * img.height;
  const rgba = img.rgba;

  let cf = IMG_CF_RGB565;
  let pixels: Uint8Array;

  if (name.includes("_8888.")) {
    cf = IMG_CF_ARGB8888;
    pixels = new Uint8Array(pixelCount * 4);
    for (let i = 0; i < pixelCount; i++) {
      const si = i * 4;
      pixels[si] = rgba[si + 2]; // B
      pixels[si + 1] = rgba[si + 1]; // G
      pixels[si + 2] = rgba[si]; // R
      pixels[si + 3] = rgba[si + 3]; // A
    }
  } else if (name.includes("_888.")) {
    cf = IMG_CF_RGB888;
    pixels = new Uint8Array(pixelCount * 3);
    for (let i = 0; i < pixelCount; i++) {
      const si = i * 4;
      const di = i * 3;
      pixels[di] = rgba[si + 2]; // B
      pixels[di + 1] = rgba[si + 1]; // G
      pixels[di + 2] = rgba[si]; // R
    }
  } else {
    // Default RGB565 LE (_0565.)
    cf = IMG_CF_RGB565;
    pixels = new Uint8Array(pixelCount * 2);
    for (let i = 0; i < pixelCount; i++) {
      const si = i * 4;
      const r = rgba[si];
      const g = rgba[si + 1];
      const b = rgba[si + 2];
      const px = ((r & 0xf8) << 8) | ((g & 0xfc) << 3) | ((b & 0xf8) >> 3);
      pixels[i * 2] = px & 0xff;
      pixels[i * 2 + 1] = (px >> 8) & 0xff;
    }
  }

  const wh = (img.height << 13) | (img.width << 2);
  const header = new Uint8Array([cf, wh & 0xff, (wh >>> 8) & 0xff, (wh >>> 16) & 0xff]);
  const payload = compressLz4 ? lz4CompressBlock(pixels) : pixels;
  return concatBytes([header, payload]);
}

// ── Main ZIP -> ATS3085S .bin compiler ────────────────────────────────────────

export interface CompiledDialResult {
  bin: Uint8Array;
  dialName: string;
  fileCount: number;
  compression: "lz4" | "none";
}

export function compileDialZipToBin(
  zipBytes: Uint8Array,
  onStage?: (msg: string) => void
): CompiledDialResult {
  onStage?.("Extracting dial package…");
  const files = unzipSync(zipBytes);
  const entries = Object.keys(files).filter((k) => !k.endsWith("/"));

  // Locate firmware/dial.json
  const dialJsonKey =
    entries.find((k) => k === "firmware/dial.json") ??
    entries.find((k) => k.endsWith("/dial.json"));
  if (!dialJsonKey) {
    throw new Error("dial.json not found in downloaded watch face zip");
  }

  const dialJsonBytes = files[dialJsonKey];
  const dialJsonStr = decodeUtf8(dialJsonBytes);
  const dialJson = JSON.parse(dialJsonStr) as {
    name?: string;
    dial_type?: number;
    dial_version?: number;
    enable_pic_compress?: number;
  };

  const dialName = String(dialJson.name ?? "CustomDial");
  const dialType = Number(dialJson.dial_type ?? 1);
  const dialVersion = Number(dialJson.dial_version ?? 1);
  const compressLz4 = true; // DialTool::encode uses ImageCompressionType.lz4 (4)
  const compressionType = compressLz4 ? COMPRESSION_LZ4 : COMPRESSION_NONE;

  // Prefix folder (usually "firmware/")
  const fwPrefix = dialJsonKey.slice(0, dialJsonKey.length - "dial.json".length);

  // Collect JSON files first
  const jsonEntries: Array<{ name: string; body: Uint8Array }> = [
    { name: "dial.json", body: pad4(dialJsonBytes) },
  ];
  const fileJsonKey = `${fwPrefix}file.json`;
  if (files[fileJsonKey]) {
    jsonEntries.push({ name: "file.json", body: pad4(files[fileJsonKey]) });
  }

  // Collect sprite image files under firmware/ (skip app_preview.png)
  const imageKeys = entries
    .filter((k) => {
      if (!k.startsWith(fwPrefix)) return false;
      const lower = k.toLowerCase();
      if (lower.endsWith("app_preview.png")) return false;
      return lower.endsWith(".png") || lower.endsWith(".bmp");
    })
    .sort();

  onStage?.(`Encoding ${imageKeys.length} assets…`);
  const imageEntries: Array<{ name: string; body: Uint8Array }> = [];
  for (let i = 0; i < imageKeys.length; i++) {
    const key = imageKeys[i];
    const bname = basename(key);
    const encoded = encodeWatchImage(bname, files[key], compressLz4);
    imageEntries.push({ name: bname, body: pad4(encoded) });
  }

  const allEntries = [...jsonEntries, ...imageEntries];
  const fileCount = allEntries.length;

  // 40-byte container header
  const header = concatBytes([
    char30(dialName),
    new Uint8Array(DIAL_MAGIC),
    new Uint8Array([dialType & 0xff]),
    u16Le(dialVersion),
    u16Le(fileCount),
    new Uint8Array([compressionType & 0xff]),
  ]);

  // 4-byte aligned file table (38 bytes per entry)
  const tableLenAligned = align4(fileCount * 38);
  let dataOffset = header.length + 4 + tableLenAligned;
  const tableParts: Uint8Array[] = [];
  const bodyParts: Uint8Array[] = [];

  for (const entry of allEntries) {
    tableParts.push(char30(entry.name), u32Le(dataOffset), u32Le(entry.body.length));
    bodyParts.push(entry.body);
    dataOffset += entry.body.length;
  }

  const tableAligned = pad4(concatBytes(tableParts));
  const payload = concatBytes([tableAligned, ...bodyParts]);
  const crc = crc32Ieee(payload);

  const bin = concatBytes([header, u32Le(crc), payload]);
  return {
    bin,
    dialName,
    fileCount,
    compression: compressLz4 ? "lz4" : "none",
  };
}

function decodeUtf8(bytes: Uint8Array): string {
  if (typeof TextDecoder !== "undefined") {
    return new TextDecoder("utf-8").decode(bytes);
  }
  let s = "";
  for (let i = 0; i < bytes.length; i++) {
    s += String.fromCharCode(bytes[i]);
  }
  return s;
}
