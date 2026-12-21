import React from "react";
import {
  ActivityIndicator,
  Modal,
  ScrollView,
  StyleSheet,
  Text,
  TouchableOpacity,
  View,
} from "react-native";
import { Ionicons } from "@expo/vector-icons";
import * as Haptics from "expo-haptics";
import { ScannedDevice } from "../ble/creekBle";
import { COLORS, WATCH_DEFAULTS } from "../theme";

interface ConnectModalProps {
  visible: boolean;
  connected: boolean;
  simMode: boolean;
  busy: boolean;
  statusText: string;
  devices: ScannedDevice[];
  onClose: () => void;
  onQuickConnect: () => void;
  onRescan: () => void;
  onSelectDevice: (id: string) => void;
  onDisconnect: () => void;
  onToggleSim: () => void;
}

export function ConnectModal({
  visible,
  connected,
  simMode,
  busy,
  statusText,
  devices,
  onClose,
  onQuickConnect,
  onRescan,
  onSelectDevice,
  onDisconnect,
  onToggleSim,
}: ConnectModalProps) {
  const tap = (fn: () => void) => {
    Haptics.selectionAsync().catch(() => {});
    fn();
  };

  return (
    <Modal visible={visible} transparent animationType="slide" onRequestClose={onClose}>
      <View style={styles.backdrop}>
        <TouchableOpacity style={styles.scrim} activeOpacity={1} onPress={onClose} />
        <View style={styles.sheet}>
          <View style={styles.handle} />

          <View style={styles.header}>
            <Text style={styles.title}>Connect Watch</Text>
            <TouchableOpacity onPress={() => tap(onClose)} style={styles.closeBtn}>
              <Ionicons name="close" size={18} color={COLORS.inkSecondary} />
            </TouchableOpacity>
          </View>

          {statusText ? (
            <View style={styles.statusBox}>
              {busy ? (
                <ActivityIndicator size="small" color={COLORS.ink} />
              ) : (
                <View
                  style={[
                    styles.statusDot,
                    { backgroundColor: connected ? COLORS.green : COLORS.amber },
                  ]}
                />
              )}
              <Text style={styles.statusText}>{statusText}</Text>
            </View>
          ) : null}

          {connected ? (
            <TouchableOpacity
              activeOpacity={0.85}
              onPress={() => tap(onDisconnect)}
              style={[styles.primaryBtn, { backgroundColor: COLORS.red }]}
            >
              <Text style={[styles.primaryText, { color: "#FFFFFF" }]}>Disconnect Watch</Text>
            </TouchableOpacity>
          ) : (
            <TouchableOpacity
              activeOpacity={0.85}
              disabled={busy}
              onPress={() => tap(onQuickConnect)}
              style={[styles.primaryBtn, { opacity: busy ? 0.65 : 1 }]}
            >
              <Text style={styles.primaryText}>Quick Connect · {WATCH_DEFAULTS.mac}</Text>
            </TouchableOpacity>
          )}

          <View style={styles.listHeader}>
            <Text style={styles.sectionTitle}>Nearby Bluetooth Devices ({devices.length})</Text>
            <TouchableOpacity onPress={() => tap(onRescan)}>
              <Text style={styles.rescanText}>Rescan</Text>
            </TouchableOpacity>
          </View>

          <ScrollView style={styles.list} contentContainerStyle={styles.listContent}>
            {devices.length === 0 ? (
              <View style={styles.emptyBox}>
                <ActivityIndicator size="small" color={COLORS.inkMuted} />
                <Text style={styles.emptyText}>Scanning for nearby watches…</Text>
              </View>
            ) : (
              devices.map((dev) => (
                <TouchableOpacity
                  key={dev.id}
                  activeOpacity={0.75}
                  disabled={busy}
                  onPress={() => tap(() => onSelectDevice(dev.id))}
                  style={[
                    styles.deviceRow,
                    dev.isBtalk && { borderColor: COLORS.green, borderWidth: 1 },
                  ]}
                >
                  <View style={styles.deviceInfo}>
                    <View style={styles.nameLine}>
                      <Text style={styles.deviceName} numberOfLines={1}>
                        {dev.name}
                      </Text>
                      {dev.alreadyConnected ? (
                        <View style={[styles.badge, { backgroundColor: COLORS.green }]}>
                          <Text style={styles.badgeText}>Connected</Text>
                        </View>
                      ) : dev.isBtalk ? (
                        <View style={[styles.badge, { backgroundColor: COLORS.blue }]}>
                          <Text style={[styles.badgeText, { color: "#FFFFFF" }]}>Watch</Text>
                        </View>
                      ) : null}
                    </View>
                    <Text style={styles.deviceId}>{dev.id}</Text>
                  </View>
                  <Text style={styles.rssi}>{dev.rssi !== null ? `${dev.rssi} dBm` : "—"}</Text>
                </TouchableOpacity>
              ))
            )}
          </ScrollView>

          <TouchableOpacity onPress={() => tap(onToggleSim)} style={styles.simBtn}>
            <Text style={styles.simText}>{simMode ? "Sim Mode: On" : "Use Sim Mode"}</Text>
          </TouchableOpacity>
        </View>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  backdrop: { flex: 1, justifyContent: "flex-end" },
  scrim: { ...StyleSheet.absoluteFill, backgroundColor: "rgba(0,0,0,0.65)" },
  sheet: {
    maxHeight: "82%",
    backgroundColor: "#111318",
    borderTopLeftRadius: 26,
    borderTopRightRadius: 26,
    paddingHorizontal: 20,
    paddingBottom: 28,
    paddingTop: 10,
  },
  handle: {
    width: 38,
    height: 4,
    borderRadius: 2,
    backgroundColor: "rgba(255,255,255,0.2)",
    alignSelf: "center",
    marginBottom: 14,
  },
  header: { flexDirection: "row", justifyContent: "space-between", alignItems: "center", marginBottom: 14 },
  title: { color: COLORS.ink, fontSize: 19, fontWeight: "700" },
  closeBtn: {
    width: 32,
    height: 32,
    borderRadius: 16,
    backgroundColor: COLORS.elevated,
    alignItems: "center",
    justifyContent: "center",
  },
  statusBox: {
    flexDirection: "row",
    alignItems: "center",
    gap: 10,
    paddingHorizontal: 14,
    paddingVertical: 11,
    borderRadius: 14,
    backgroundColor: COLORS.card,
    marginBottom: 12,
  },
  statusDot: { width: 8, height: 8, borderRadius: 4 },
  statusText: { color: COLORS.inkSecondary, fontSize: 13, flex: 1 },
  primaryBtn: {
    backgroundColor: "#F5F7FA",
    paddingVertical: 14,
    borderRadius: 999,
    alignItems: "center",
    marginBottom: 18,
  },
  primaryText: { color: "#090A0C", fontSize: 14, fontWeight: "600" },
  listHeader: { flexDirection: "row", justifyContent: "space-between", alignItems: "center", marginBottom: 10 },
  sectionTitle: { color: COLORS.inkSecondary, fontSize: 13, fontWeight: "500" },
  rescanText: { color: COLORS.blue, fontSize: 13, fontWeight: "600" },
  list: { maxHeight: 240, marginBottom: 12 },
  listContent: { gap: 8 },
  emptyBox: {
    alignItems: "center",
    gap: 10,
    paddingVertical: 28,
    borderRadius: 16,
    backgroundColor: COLORS.card,
  },
  emptyText: { color: COLORS.inkMuted, fontSize: 13 },
  deviceRow: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    padding: 14,
    borderRadius: 16,
    backgroundColor: COLORS.card,
  },
  deviceInfo: { flex: 1, marginRight: 10 },
  nameLine: { flexDirection: "row", alignItems: "center", gap: 8 },
  deviceName: { color: COLORS.ink, fontSize: 15, fontWeight: "600", flexShrink: 1 },
  deviceId: { color: COLORS.inkMuted, fontSize: 11, fontFamily: "monospace", marginTop: 2 },
  badge: { paddingHorizontal: 7, paddingVertical: 2, borderRadius: 6 },
  badgeText: { color: "#090A0C", fontSize: 10, fontWeight: "700" },
  rssi: { color: COLORS.inkSecondary, fontSize: 12 },
  simBtn: {
    paddingVertical: 12,
    borderRadius: 999,
    backgroundColor: COLORS.card,
    alignItems: "center",
  },
  simText: { color: COLORS.inkSecondary, fontSize: 13, fontWeight: "600" },
});
