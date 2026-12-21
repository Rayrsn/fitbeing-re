// Restrained luxury dark industrial design system for Btalk 3 GPS companion

export const COLORS = {
  bg: "#090A0C",
  card: "#14161B",
  cardPressed: "#1C1F26",
  elevated: "#1B1E24",
  hairline: "rgba(255, 255, 255, 0.06)",
  hairlineStrong: "rgba(255, 255, 255, 0.12)",
  ink: "#F5F7FA",
  inkSecondary: "#8A909E",
  inkMuted: "#5B6170",
  green: "#22C55E",
  blue: "#3B82F6",
  orange: "#F97316",
  red: "#EF4444",
  purple: "#8B5CF6",
  amber: "#F59E0B",
  cyan: "#06B6D4",
  pink: "#EC4899",
  grayIcon: "#4B5563",
  lime: "#D9F93B",
} as const;

export type DialThumbStyle = "bold" | "chrono" | "minimal" | "ring" | "purple";

export interface DialPaletteMeta {
  label: string;
  accent: string;
  secondary: string;
  style: DialThumbStyle;
}

export const DIAL_PALETTES: Record<string, DialPaletteMeta> = {
  "Twisted061109_02.bin": {
    label: "Twisted Bold",
    accent: "#D9F93B",
    secondary: "#1A1C1E",
    style: "bold",
  },
  "CW07B_0415_01.bin": {
    label: "Chronograph",
    accent: "#C8A97E",
    secondary: "#2E323A",
    style: "chrono",
  },
  "CW06G_187_04@LC.bin": {
    label: "Lumen Track",
    accent: "#A855F7",
    secondary: "#1F1630",
    style: "purple",
  },
  "Fun061101_02.bin": {
    label: "Neon Lime",
    accent: "#A3E635",
    secondary: "#171A14",
    style: "minimal",
  },
  "bymm_1023_03.bin": {
    label: "Circular Ring",
    accent: "#EF4444",
    secondary: "#1D1517",
    style: "ring",
  },
  "Cla06_1127_13.bin": {
    label: "Heritage 13",
    accent: "#E5E7EB",
    secondary: "#26282E",
    style: "chrono",
  },
  "Cla06_1208_41.bin": {
    label: "Solar Dual",
    accent: "#60A5FA",
    secondary: "#172030",
    style: "ring",
  },
};

export const WATCH_DEFAULTS = {
  name: "Btalk 3 GPS",
  codename: "leopard",
  mac: "F4:4E:FD:A2:F2:6F",
  deviceId: 4058,
  serial: "0HBBYMMCEMSAABP3A",
  osVersion: "Kriki OS V1.0.4",
  gnss: "UC6228CI",
  display: "466×466",
  mtu: 244,
  totalBytes: 3112960,
  freeBytes: 1474560,
  activeDial: "Twisted061109_02.bin",
};
