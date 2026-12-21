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
import * as Haptics from "expo-haptics";
import { ScannedDevice } from "../ble/creekBle";
import { COLORS, WATCH_DEFAULTS } from "../theme";

interface ConnectModalProps {
  visible: boolean;
  connected: boolean;
  simMode: boolean;
  accentColor: string;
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
  accentColor,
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
    <Modal
      visible={visible}
      transparent
      animationType="slide"
      onRequestClose={onClose}
    >
      <View style={styles.backdrop}>
        <TouchableOpacity style={styles.scrim} activeOpacity={1} onPress={onClose} />
        <View style={styles.sheet}>
          <View style={styles.handle} />

          <View style={styles.header}>
            <View>
              <Text style={styles.eyebrow}>BLUETOOTH RADAR</Text>
              <Text style={styles.title}>
                CONNECT <Text style={{ color: accentColor }}>WATCH</Text>
              </Text>
            </View>
            <TouchableOpacity onPress={() => tap(onClose)} style={styles.closeBtn}>
              <Text style={styles.closeText}>✕</Text>
            </TouchableOpacity>
          </View>

          {statusText ? (
            <View style={styles.statusBox}>
              {busy ? (
                <ActivityIndicator size="small" color={accentColor} />
              ) : (
                <View
                  style={[
                    styles.statusDot,
                    { backgroundColor: connected ? COLORS.mint : COLORS.amber },
                  ]}
                />
              )}
              <Text style={styles.statusText}>{statusText}</Text>
            </View>
          ) : null}

          {/* Primary one-tap action */}
          {connected ? (
            <TouchableOpacity
              activeOpacity={0.82}
              onPress={() => tap(onDisconnect)}
              style={[styles.primaryBtn, { backgroundColor: COLORS.coral }]}
            >
              <Text style={styles.primaryText}>DISCONNECT WATCH</Text>
            </TouchableOpacity>
          ) : (
            <TouchableOpacity
              activeOpacity={0.82}
              disabled={busy}
              onPress={() => tap(onQuickConnect)}
              style={[styles.primaryBtn, { backgroundColor: accentColor, opacity: busy ? 0.65 : 1 }]}
            >
              <Text style={styles.primaryText}>
                QUICK CONNECT · {WATCH_DEFAULTS.mac}
              </Text>
            </TouchableOpacity>
          )}

          {/* Nearby devices list */}
          <View style={styles.listHeader}>
            <Text style={styles.sectionTitle}>NEARBY BLE DEVICES ({devices.length})</Text>
            <TouchableOpacity onPress={() => tap(onRescan)}>
              <Text style={[styles.rescanText, { color: accentColor }]}>RESCAN</Text>
            </TouchableOpacity>
          </View>

          <ScrollView style={styles.list} contentContainerStyle={styles.listContent}>
            {devices.length === 0 ? (
              <View style={styles.emptyBox}>
                <ActivityIndicator size="small" color={COLORS.muted} />
                <Text style={styles.emptyText}>
                  Scanning for nearby watches…
                </Text>
              </View>
            ) : (
              devices.map((dev) => (
                <TouchableOpacity
                  key={dev.id}
                  activeOpacity={0.78}
                  disabled={busy}
                  onPress={() => tap(() => onSelectDevice(dev.id))}
                  style={[
                    styles.deviceRow,
                    dev.isBtalk && { borderColor: accentColor },
                  ]}
                >
                  <View style={styles.deviceInfo}>
                    <View style={styles.nameLine}>
                      <Text style={styles.deviceName} numberOfLines={1}>
                        {dev.name}
                      </Text>
                      {dev.alreadyConnected ? (
                        <View style={[styles.badge, { backgroundColor: COLORS.mint }]}>
                          <Text style={styles.badgeText}>CONNECTED</Text>
                        </View>
                      ) : dev.isBtalk ? (
                        <View style={[styles.badge, { backgroundColor: accentColor }]}>
                          <Text style={styles.badgeText}>BTALK</Text>
                        </View>
                      ) : null}
                    </View>
                    <Text style={styles.deviceId}>{dev.id}</Text>
                  </View>
                  <Text style={styles.rssi}>
                    {dev.rssi !== null ? `${dev.rssi} dBm` : "—"}
                  </Text>
                </TouchableOpacity>
              ))
            )}
          </ScrollView>

          <View style={styles.footer}>
            <TouchableOpacity
              onPress={() => tap(onToggleSim)}
              style={[
                styles.simBtn,
                { borderColor: simMode ? COLORS.amber : COLORS.hairlineBright },
              ]}
            >
              <Text style={[styles.simText, { color: simMode ? COLORS.amber : COLORS.inkSoft }]}>
                {simMode ? "SIM MODE: ON" : "USE SIM MODE"}
              </Text>
            </TouchableOpacity>
            <Text style={styles.tip}>
              Tip: If FitBeing is holding the watch, Quick Connect attaches automatically or close FitBeing first.
            </Text>
          </View>
        </View>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  backdrop: {
    flex: 1,
    justifyContent: "flex-end",
  },
  scrim: {
    ...StyleSheet.absoluteFill,
    backgroundColor: "rgba(0,0,0,0.68)",
  },
  sheet: {
    maxHeight: "82%",
    backgroundColor: "#0B0D12",
    borderTopLeftRadius: 30,
    borderTopRightRadius: 30,
    borderTopWidth: 1,
    borderColor: COLORS.hairlineBright,
    paddingHorizontal: 20,
    paddingBottom: 28,
    paddingTop: 10,
  },
  handle: {
    width: 42,
    height: 4,
    borderRadius: 2,
    backgroundColor: "rgba(255,255,255,0.2)",
    alignSelf: "center",
    marginBottom: 14,
  },
  header: {
    flexDirection: "row",
    justifyContent: "space-between",
    alignItems: "center",
    marginBottom: 14,
  },
  eyebrow: { color: COLORS.muted, fontSize: 10, fontWeight: "700", letterSpacing: 2.2 },
  title: { color: COLORS.ink, fontSize: 22, fontWeight: "900", letterSpacing: 1 },
  closeBtn: {
    width: 34,
    height: 34,
    borderRadius: 17,
    backgroundColor: COLORS.glassStrong,
    alignItems: "center",
    justifyContent: "center",
  },
  closeText: { color: COLORS.inkSoft, fontSize: 14, fontWeight: "800" },
  statusBox: {
    flexDirection: "row",
    alignItems: "center",
    gap: 10,
    paddingHorizontal: 14,
    paddingVertical: 10,
    borderRadius: 14,
    backgroundColor: COLORS.glass,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    marginBottom: 12,
  },
  statusDot: { width: 8, height: 8, borderRadius: 4 },
  statusText: { color: COLORS.inkSoft, fontSize: 12, fontWeight: "600", flex: 1 },
  primaryBtn: {
    paddingVertical: 15,
    borderRadius: 16,
    alignItems: "center",
    marginBottom: 18,
  },
  primaryText: { color: COLORS.void, fontSize: 11, fontWeight: "900", letterSpacing: 1.4 },
  listHeader: {
    flexDirection: "row",
    justifyContent: "space-between",
    alignItems: "center",
    marginBottom: 10,
  },
  sectionTitle: { color: COLORS.muted, fontSize: 10, fontWeight: "800", letterSpacing: 1.6 },
  rescanText: { fontSize: 10, fontWeight: "900", letterSpacing: 1.4 },
  list: { maxHeight: 240, marginBottom: 14 },
  listContent: { gap: 8 },
  emptyBox: {
    alignItems: "center",
    justifyContent: "center",
    gap: 10,
    paddingVertical: 28,
    borderRadius: 18,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    backgroundColor: COLORS.glass,
  },
  emptyText: { color: COLORS.muted, fontSize: 12, fontWeight: "600" },
  deviceRow: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    padding: 14,
    borderRadius: 16,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    backgroundColor: COLORS.glass,
  },
  deviceInfo: { flex: 1, marginRight: 10 },
  nameLine: { flexDirection: "row", alignItems: "center", gap: 8 },
  deviceName: { color: COLORS.ink, fontSize: 14, fontWeight: "800", flexShrink: 1 },
  deviceId: { color: COLORS.muted, fontSize: 11, fontFamily: "monospace", marginTop: 2 },
  badge: { paddingHorizontal: 7, paddingVertical: 2, borderRadius: 6 },
  badgeText: { color: COLORS.void, fontSize: 9, fontWeight: "900", letterSpacing: 0.8 },
  rssi: { color: COLORS.inkSoft, fontSize: 11, fontWeight: "700" },
  footer: { gap: 10 },
  simBtn: {
    paddingVertical: 11,
    borderRadius: 14,
    borderWidth: 1,
    alignItems: "center",
  },
  simText: { fontSize: 11, fontWeight: "800", letterSpacing: 1.4 },
  tip: { color: COLORS.muted, fontSize: 10, textAlign: "center", lineHeight: 15 },
});
