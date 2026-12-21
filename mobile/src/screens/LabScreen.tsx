import React, { useState } from "react";
import { ScrollView, StyleSheet, Text, TextInput, TouchableOpacity, View } from "react-native";
import * as Haptics from "expo-haptics";
import { BleLogEntry } from "../ble/creekBle";
import { hexToBytes } from "../protocol/creekProto";
import { COLORS } from "../theme";

interface LabScreenProps {
  logs: BleLogEntry[];
  simMode: boolean;
  accentColor: string;
  onToggleSim: () => void;
  onRunRaw: (cmdId: number, payloadHex: string) => void;
  onClearLogs: () => void;
}

const PRESETS: { label: string; cmd: number; hex: string }[] = [
  { label: "INFO", cmd: 0x0001, hex: "" },
  { label: "SCREEN", cmd: 0x0009, hex: "0801" },
  { label: "SPORTS", cmd: 0x0015, hex: "" },
  { label: "DIALS", cmd: 0x0016, hex: "" },
  { label: "TABLE", cmd: 0x001e, hex: "" },
  { label: "MTU", cmd: 0x0022, hex: "0801" },
];

export function LabScreen({
  logs,
  simMode,
  accentColor,
  onToggleSim,
  onRunRaw,
  onClearLogs,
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
    <ScrollView
      style={styles.root}
      contentContainerStyle={styles.content}
      showsVerticalScrollIndicator={false}
    >
      <View style={styles.header}>
        <View>
          <Text style={styles.eyebrow}>RAW PROTOCOL CONSOLE</Text>
          <Text style={styles.title}>
            BLE <Text style={{ color: accentColor }}>LAB</Text>
          </Text>
        </View>
        <TouchableOpacity
          onPress={() => {
            Haptics.selectionAsync().catch(() => {});
            onToggleSim();
          }}
          style={[
            styles.modeBadge,
            { borderColor: simMode ? COLORS.amber : COLORS.mint },
          ]}
        >
          <Text style={{ color: simMode ? COLORS.amber : COLORS.mint, fontSize: 10, fontWeight: "800" }}>
            {simMode ? "SIM" : "LIVE"}
          </Text>
        </TouchableOpacity>
      </View>

      {/* Preset Commands */}
      <View style={styles.presetGrid}>
        {PRESETS.map((p) => (
          <TouchableOpacity
            key={p.label}
            activeOpacity={0.78}
            onPress={() => {
              Haptics.impactAsync(Haptics.ImpactFeedbackStyle.Light).catch(() => {});
              onRunRaw(p.cmd, p.hex);
            }}
            style={styles.presetChip}
          >
            <Text style={styles.presetLabel}>{p.label}</Text>
            <Text style={styles.presetHex}>0x{p.cmd.toString(16).padStart(4, "0")}</Text>
          </TouchableOpacity>
        ))}
      </View>

      {/* Custom Frame Sender */}
      <View style={styles.sender}>
        <TextInput
          value={cmdInput}
          onChangeText={setCmdInput}
          placeholder="0x0009"
          placeholderTextColor={COLORS.muted}
          style={[styles.input, { flex: 0.9 }]}
        />
        <TextInput
          value={hexInput}
          onChangeText={setHexInput}
          placeholder="payload hex (e.g. 0801)"
          placeholderTextColor={COLORS.muted}
          style={[styles.input, { flex: 1.8 }]}
        />
        <TouchableOpacity
          onPress={sendCustom}
          style={[styles.sendBtn, { backgroundColor: accentColor }]}
        >
          <Text style={styles.sendText}>TX</Text>
        </TouchableOpacity>
      </View>

      {/* Live Frame Log */}
      <View style={styles.logHeader}>
        <Text style={styles.sectionTitle}>FRAME STREAM ({logs.length})</Text>
        <TouchableOpacity onPress={onClearLogs}>
          <Text style={styles.clearText}>CLEAR</Text>
        </TouchableOpacity>
      </View>

      <View style={styles.logCard}>
        {logs.length === 0 ? (
          <Text style={styles.empty}>Tap any command above to inspect TX/RX frames & CRC-16.</Text>
        ) : (
          logs.slice(0, 30).map((entry) => {
            const dirColor =
              entry.dir === "TX"
                ? COLORS.cyan
                : entry.dir === "RX"
                ? COLORS.mint
                : COLORS.amber;
            return (
              <View key={entry.id} style={styles.logRow}>
                <View style={styles.logMeta}>
                  <Text style={[styles.dirBadge, { color: dirColor }]}>{entry.dir}</Text>
                  <Text style={styles.cmdText}>{entry.cmdHex}</Text>
                  <Text style={styles.tsText}>{entry.ts}</Text>
                  {entry.crcValid !== null ? (
                    <Text
                      style={[
                        styles.crcText,
                        { color: entry.crcValid ? COLORS.mint : COLORS.danger },
                      ]}
                    >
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
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  root: { flex: 1, backgroundColor: "transparent" },
  content: { paddingHorizontal: 20, paddingTop: 14, paddingBottom: 118 },
  header: { flexDirection: "row", justifyContent: "space-between", alignItems: "center", marginBottom: 16 },
  eyebrow: { color: COLORS.muted, fontSize: 10, fontWeight: "700", letterSpacing: 2.2 },
  title: { color: COLORS.ink, fontSize: 26, fontWeight: "900", letterSpacing: 1 },
  modeBadge: { paddingHorizontal: 14, paddingVertical: 7, borderRadius: 999, borderWidth: 1 },
  presetGrid: { flexDirection: "row", flexWrap: "wrap", gap: 8, marginBottom: 12 },
  presetChip: {
    width: "31%",
    paddingVertical: 10,
    borderRadius: 14,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    backgroundColor: COLORS.glass,
    alignItems: "center",
  },
  presetLabel: { color: COLORS.ink, fontSize: 11, fontWeight: "800", letterSpacing: 1.2 },
  presetHex: { color: COLORS.muted, fontSize: 10, marginTop: 2 },
  sender: { flexDirection: "row", gap: 8, marginBottom: 16 },
  input: {
    backgroundColor: COLORS.glass,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    borderRadius: 12,
    paddingHorizontal: 12,
    paddingVertical: 10,
    color: COLORS.ink,
    fontSize: 12,
    fontFamily: "monospace",
  },
  sendBtn: { paddingHorizontal: 18, borderRadius: 12, justifyContent: "center" },
  sendText: { color: COLORS.void, fontSize: 12, fontWeight: "900", letterSpacing: 1.2 },
  logHeader: { flexDirection: "row", justifyContent: "space-between", alignItems: "center", marginBottom: 8 },
  sectionTitle: { color: COLORS.muted, fontSize: 10, fontWeight: "800", letterSpacing: 1.8 },
  clearText: { color: COLORS.coral, fontSize: 10, fontWeight: "800", letterSpacing: 1.4 },
  logCard: {
    borderRadius: 20,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    backgroundColor: COLORS.surface,
    padding: 12,
    gap: 10,
  },
  empty: { color: COLORS.muted, fontSize: 12, textAlign: "center", paddingVertical: 18 },
  logRow: { borderBottomWidth: 1, borderBottomColor: COLORS.hairline, paddingBottom: 10 },
  logMeta: { flexDirection: "row", alignItems: "center", gap: 8, marginBottom: 4 },
  dirBadge: { fontSize: 10, fontWeight: "900", letterSpacing: 1 },
  cmdText: { color: COLORS.ink, fontSize: 11, fontWeight: "800", fontFamily: "monospace" },
  tsText: { color: COLORS.muted, fontSize: 10, marginLeft: "auto" },
  crcText: { fontSize: 10, fontWeight: "800" },
  hexLine: { color: COLORS.muted, fontSize: 10, fontFamily: "monospace", marginBottom: 3 },
  decodedLine: { color: COLORS.inkSoft, fontSize: 11, fontFamily: "monospace" },
});
