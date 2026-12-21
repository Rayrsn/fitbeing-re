// Editorial luxury cyber-horology design system for LEOPARD // OS

export const COLORS = {
  void: "#050608",
  surface: "#0C0E13",
  glass: "rgba(255, 255, 255, 0.045)",
  glassStrong: "rgba(255, 255, 255, 0.08)",
  hairline: "rgba(255, 255, 255, 0.09)",
  hairlineBright: "rgba(255, 255, 255, 0.18)",
  ink: "#F4F6FA",
  inkSoft: "#B8C0D0",
  muted: "#6F7788",
  mint: "#00F5A0",
  coral: "#FF4D8D",
  amber: "#FFB800",
  violet: "#6C63FF",
  cyan: "#00D9F5",
  danger: "#FF5A6E",
} as const;

export const DIAL_PALETTES: Record<
  string,
  { label: string; accent: string; secondary: string; tag: string }
> = {
  "Twisted061109_02.bin": {
    label: "Twisted Kinetic",
    accent: "#00F5A0",
    secondary: "#00D9F5",
    tag: "ACTIVE",
  },
  "CW07B_0415_01.bin": {
    label: "Obsidian Chrono",
    accent: "#FFB800",
    secondary: "#FF6B35",
    tag: "ANALOG",
  },
  "CW06G_187_04@LC.bin": {
    label: "Lumen Grid",
    accent: "#6C63FF",
    secondary: "#00D9F5",
    tag: "CYBER",
  },
  "Fun061101_02.bin": {
    label: "Neon Pop",
    accent: "#FF4D8D",
    secondary: "#FFB800",
    tag: "PLAY",
  },
  "bymm_1023_03.bin": {
    label: "Minimal Pulse",
    accent: "#00D9F5",
    secondary: "#6C63FF",
    tag: "MINIMAL",
  },
  "Cla06_1127_13.bin": {
    label: "Heritage 13",
    accent: "#F4F6FA",
    secondary: "#FFB800",
    tag: "CLASSIC",
  },
  "Cla06_1208_41.bin": {
    label: "Solar Dual",
    accent: "#FF6B35",
    secondary: "#FF4D8D",
    tag: "DUAL",
  },
};

export const WATCH_DEFAULTS = {
  name: "Btalk 3 GPS",
  codename: "leopard",
  mac: "F4:4E:FD:A2:F2:6F",
  deviceId: 4058,
  gnss: "UC6228CI",
  display: "466×466",
  mtu: 244,
  totalBytes: 3112960,
  freeBytes: 1474560,
  activeDial: "Twisted061109_02.bin",
};
