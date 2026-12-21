import React, { useState } from "react";
import { StyleSheet, Text, TextInput, TouchableOpacity, View } from "react-native";
import * as Haptics from "expo-haptics";
import { BleLogEntry } from "../ble/creekBle";
import { SubScreenShell } from "../components/UiKit";
import { COLORS } from "../theme";

interface LabScreenProps {
  logs: BleLogEntry[];
  simMode: boolean;
  onToggleSim: () => void;
  onRunRaw: (cmdId: number, payloadHex: string) => void;
  onClearLogs: () => void;
  onBack: () => void;
}

const PRESETS: { label: string; cmd: number; hex: string }[] = [
  { label: "Info", cmd: 0x0001, hex: "" },
  { label: "Screen", cmd: 0x0009, hex: "0801" },
  { label: "Sports", cmd: 0x0015, hex: "" },
  { label: "Dials", cmd: 0x0016, hex: "" },
  { label: "Table", cmd: 0x001e, hex: "" },
  { label: "MTU", cmd: 0x0022, hex: "0801" },
];

export function LabScreen({
  logs,
  simMode,
  onToggleSim,
  onRunRaw,
  onClearLogs,
  onBack,
}: LabScreenProps) {
  const [cmdInput, setCmdInput] = useState("0x0001");
  const [hexInput, setHexInput] = useState("");

  const sendCustom = () => {
    Haptics.selectionAsync().catch(() => {});
    const cid = parseInt(cmdInput.trim(), 16);
    if (Number.isNaN(cid)) return;
    onRunRaw(cid, hexInput.trim());
  };

  return (
    <SubScreenShell
      title="Developer BLE Lab"
      onBack={onBack}
      right={
        <TouchableOpacity onPress={onToggleSim} style={styles.modePill}>
          <Text style={{ color: simMode ? COLORS.amber : COLORS.green, fontSize: 11, fontWeight: "700" }}>
            {simMode ? "SIM" : "LIVE"}
          </Text>
        </TouchableOpacity>
      }
    >
      <View style={styles.presetGrid}>
        {PRESETS.map((p) => (
          <TouchableOpacity
            key={p.label}
            activeOpacity={0.75}
            onPress={() => {
              Haptics.selectionAsync().catch(() => {});
              onRunRaw(p.cmd, p.hex);
            }}
            style={styles.presetChip}
          >
            <Text style={styles.presetLabel}>{p.label}</Text>
            <Text style={styles.presetHex}>0x{p.cmd.toString(16).padStart(4, "0")}</Text>
          </TouchableOpacity>
        ))}
      </View>

      <View style={styles.sender}>
        <TextInput
          value={cmdInput}
          onChangeText={setCmdInput}
          placeholder="0x0009"
          placeholderTextColor={COLORS.inkMuted}
          style={[styles.input, { flex: 0.9 }]}
        />
        <TextInput
          value={hexInput}
          onChangeText={setHexInput}
          placeholder="payload hex (e.g. 0801)"
          placeholderTextColor={COLORS.inkMuted}
          style={[styles.input, { flex: 1.8 }]}
        />
        <TouchableOpacity onPress={sendCustom} style={styles.sendBtn}>
          <Text style={styles.sendText}>Send</Text>
        </TouchableOpacity>
      </View>

      <View style={styles.logHeader}>
        <Text style={styles.sectionTitle}>Frame Stream ({logs.length})</Text>
        <TouchableOpacity onPress={onClearLogs}>
          <Text style={styles.clearText}>Clear</Text>
        </TouchableOpacity>
      </View>

      <View style={styles.logCard}>
        {logs.length === 0 ? (
          <Text style={styles.empty}>Tap any command above to inspect TX/RX frames and CRC-16.</Text>
        ) : (
          logs.slice(0, 30).map((entry) => {
            const dirColor =
              entry.dir === "TX" ? COLORS.blue : entry.dir === "RX" ? COLORS.green : COLORS.amber;
            return (
              <View key={entry.id} style={styles.logRow}>
                <View style={styles.logMeta}>
                  <Text style={[styles.dirBadge, { color: dirColor }]}>{entry.dir}</Text>
                  <Text style={styles.cmdText}>{entry.cmdHex}</Text>
                  <Text style={styles.tsText}>{entry.ts}</Text>
                  {entry.crcValid !== null ? (
                    <Text style={{ color: entry.crcValid ? COLORS.green : COLORS.red, fontSize: 10, fontWeight: "700" }}>
                      {entry.crcValid ? "CRC ✓" : "CRC ✗"}
                    </Text>
                  ) : null}
                </View>
                {entry.hex ? (
                  <Text style={styles.hexLine} numberOfLines={2}>
                    {entry.hex}
                  </Text>
                ) : null}
                <Text style={styles.decodedLine}>{entry.decoded}</Text>
              </View>
            );
          })
        )}
      </View>
    </SubScreenShell>
  );
}

const styles = StyleSheet.create({
  modePill: {
    paddingHorizontal: 10,
    paddingVertical: 5,
    borderRadius: 999,
    backgroundColor: COLORS.card,
  },
  presetGrid: { flexDirection: "row", flexWrap: "wrap", gap: 8, marginBottom: 12 },
  presetChip: {
    width: "31%",
    paddingVertical: 11,
    borderRadius: 14,
    backgroundColor: COLORS.card,
    alignItems: "center",
  },
  presetLabel: { color: COLORS.ink, fontSize: 13, fontWeight: "600" },
  presetHex: { color: COLORS.inkMuted, fontSize: 11, marginTop: 2, fontFamily: "monospace" },
  sender: { flexDirection: "row", gap: 8, marginBottom: 18 },
  input: {
    backgroundColor: COLORS.card,
    borderRadius: 12,
    paddingHorizontal: 12,
    paddingVertical: 11,
    color: COLORS.ink,
    fontSize: 12,
    fontFamily: "monospace",
  },
  sendBtn: {
    backgroundColor: "#F5F7FA",
    paddingHorizontal: 16,
    borderRadius: 12,
    justifyContent: "center",
  },
  sendText: { color: "#090A0C", fontSize: 13, fontWeight: "600" },
  logHeader: { flexDirection: "row", justifyContent: "space-between", marginBottom: 8, paddingHorizontal: 4 },
  sectionTitle: { color: COLORS.inkSecondary, fontSize: 13, fontWeight: "500" },
  clearText: { color: COLORS.red, fontSize: 13, fontWeight: "500" },
  logCard: { backgroundColor: COLORS.card, borderRadius: 18, padding: 12, gap: 10 },
  empty: { color: COLORS.inkMuted, fontSize: 13, textAlign: "center", paddingVertical: 18 },
  logRow: { borderBottomWidth: StyleSheet.hairlineWidth, borderBottomColor: COLORS.hairline, paddingBottom: 10 },
  logMeta: { flexDirection: "row", alignItems: "center", gap: 8, marginBottom: 4 },
  dirBadge: { fontSize: 11, fontWeight: "700" },
  cmdText: { color: COLORS.ink, fontSize: 11, fontWeight: "600", fontFamily: "monospace" },
  tsText: { color: COLORS.inkMuted, fontSize: 10, marginLeft: "auto" },
  hexLine: { color: COLORS.inkMuted, fontSize: 10, fontFamily: "monospace", marginBottom: 3 },
  decodedLine: { color: COLORS.inkSecondary, fontSize: 11, fontFamily: "monospace" },
});
