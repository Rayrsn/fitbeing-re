import React from "react";
import { ScrollView, StyleSheet, Text, TouchableOpacity, View } from "react-native";
import { LinearGradient } from "expo-linear-gradient";
import * as Haptics from "expo-haptics";
import { WatchScene3D } from "../components/WatchScene3D";
import { DeviceInfo } from "../protocol/creekProto";
import { COLORS, DIAL_PALETTES, WATCH_DEFAULTS } from "../theme";

interface StudioScreenProps {
  accentColor: string;
  activeDial: string;
  deviceInfo: DeviceInfo;
  mtu: number;
  connected: boolean;
  simMode: boolean;
  exploded: boolean;
  wireframe: boolean;
  pulseTrigger: number;
  onToggleConnect: () => void;
  onToggleExplode: () => void;
  onToggleWire: () => void;
  onPulse: () => void;
  onSyncTime: () => void;
  onFindWatch: () => void;
  onRefresh: () => void;
  statusMsg: string;
}

export function StudioScreen({
  accentColor,
  activeDial,
  deviceInfo,
  mtu,
  connected,
  simMode,
  exploded,
  wireframe,
  pulseTrigger,
  onToggleConnect,
  onToggleExplode,
  onToggleWire,
  onPulse,
  onSyncTime,
  onFindWatch,
  onRefresh,
  statusMsg,
}: StudioScreenProps) {
  const dialMeta = DIAL_PALETTES[activeDial] ?? { label: activeDial, tag: "DIAL" };

  const fire = (fn: () => void) => {
    Haptics.impactAsync(Haptics.ImpactFeedbackStyle.Light).catch(() => {});
    fn();
  };

  return (
    <ScrollView
      style={styles.root}
      contentContainerStyle={styles.content}
      showsVerticalScrollIndicator={false}
    >
      {/* Editorial Header */}
      <View style={styles.header}>
        <View>
          <Text style={styles.eyebrow}>ZEBLAZE · {WATCH_DEFAULTS.codename.toUpperCase()}</Text>
          <Text style={styles.title}>
            LEOPARD <Text style={{ color: accentColor }}>//</Text> OS
          </Text>
        </View>
        <TouchableOpacity
          activeOpacity={0.75}
          onPress={() => fire(onToggleConnect)}
          style={[
            styles.statusPill,
            {
              borderColor: connected ? COLORS.mint : COLORS.hairlineBright,
              backgroundColor: connected ? "rgba(0,245,160,0.12)" : COLORS.glass,
            },
          ]}
        >
          <View
            style={[
              styles.dot,
              { backgroundColor: connected ? COLORS.mint : COLORS.amber },
            ]}
          />
          <Text style={styles.statusText}>
            {connected ? "LIVE BLE" : simMode ? "SIM MODE" : "CONNECT"}
          </Text>
        </TouchableOpacity>
      </View>

      {/* Hero 3D Watch Stage */}
      <View style={styles.stageCard}>
        <LinearGradient
          colors={[`${accentColor}20`, "rgba(12,14,19,0.2)", "rgba(5,6,8,0.9)"]}
          style={StyleSheet.absoluteFill}
        />
        <WatchScene3D
          accentColor={accentColor}
          wireframeMode={wireframe}
          explodedMode={exploded}
          pulseTrigger={pulseTrigger}
          height={330}
        />
        <Text style={styles.stageHint}>DRAG TO ORBIT · TAP FOR PULSE</Text>

        {/* Floating 3D mode chips */}
        <View style={styles.chipRow}>
          <TouchableOpacity
            onPress={() => fire(onToggleExplode)}
            style={[
              styles.chip,
              exploded && { backgroundColor: accentColor, borderColor: accentColor },
            ]}
          >
            <Text style={[styles.chipText, exploded && styles.chipTextActive]}>
              EXPLODE
            </Text>
          </TouchableOpacity>
          <TouchableOpacity
            onPress={() => fire(onToggleWire)}
            style={[
              styles.chip,
              wireframe && { backgroundColor: accentColor, borderColor: accentColor },
            ]}
          >
            <Text style={[styles.chipText, wireframe && styles.chipTextActive]}>
              WIRE
            </Text>
          </TouchableOpacity>
          <TouchableOpacity onPress={() => fire(onPulse)} style={styles.chip}>
            <Text style={styles.chipText}>PULSE</Text>
          </TouchableOpacity>
        </View>
      </View>

      {/* Quick Hardware Actions */}
      <View style={styles.actionRow}>
        <TouchableOpacity
          activeOpacity={0.8}
          onPress={() => fire(onSyncTime)}
          style={[styles.primaryBtn, { backgroundColor: accentColor }]}
        >
          <Text style={styles.primaryBtnText}>SYNC TIME</Text>
        </TouchableOpacity>
        <TouchableOpacity
          activeOpacity={0.8}
          onPress={() => fire(onFindWatch)}
          style={styles.secondaryBtn}
        >
          <Text style={styles.secondaryBtnText}>FIND</Text>
        </TouchableOpacity>
        <TouchableOpacity
          activeOpacity={0.8}
          onPress={() => fire(onRefresh)}
          style={styles.secondaryBtn}
        >
          <Text style={styles.secondaryBtnText}>READ</Text>
        </TouchableOpacity>
      </View>

      {statusMsg ? <Text style={styles.feedback}>{statusMsg}</Text> : null}

      {/* Glassmorphic Telemetry Bento Grid */}
      <View style={styles.bentoGrid}>
        <View style={[styles.bentoCard, styles.bentoWide]}>
          <Text style={styles.cardLabel}>BATTERY CELL</Text>
          <View style={styles.rowBetween}>
            <Text style={styles.metricHero}>
              {deviceInfo.batteryPct}
              <Text style={[styles.metricUnit, { color: accentColor }]}>%</Text>
            </Text>
            <Text style={styles.metricSub}>{deviceInfo.batteryMv} mV · HEALTHY</Text>
          </View>
          <View style={styles.barTrack}>
            <View
              style={[
                styles.barFill,
                { width: `${deviceInfo.batteryPct}%`, backgroundColor: accentColor },
              ]}
            />
          </View>
        </View>

        <View style={styles.bentoRow}>
          <View style={styles.bentoCard}>
            <Text style={styles.cardLabel}>GNSS CORE</Text>
            <Text style={styles.metricVal}>{deviceInfo.gnssModule}</Text>
            <Text style={styles.metricSub}>.agnss ready</Text>
          </View>
          <View style={styles.bentoCard}>
            <Text style={styles.cardLabel}>DISPLAY</Text>
            <Text style={styles.metricVal}>{deviceInfo.screen}</Text>
            <Text style={styles.metricSub}>r={deviceInfo.screenRadius}px</Text>
          </View>
        </View>

        <View style={styles.bentoRow}>
          <View style={styles.bentoCard}>
            <Text style={styles.cardLabel}>BLE MTU</Text>
            <Text style={styles.metricVal}>{mtu} B</Text>
            <Text style={styles.metricSub}>0xC1..C3 CRC16</Text>
          </View>
          <View style={styles.bentoCard}>
            <Text style={styles.cardLabel}>ACTIVE DIAL</Text>
            <Text style={[styles.metricVal, { color: accentColor }]} numberOfLines={1}>
              {dialMeta.label}
            </Text>
            <Text style={styles.metricSub} numberOfLines={1}>
              {activeDial}
            </Text>
          </View>
        </View>
      </View>
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  root: { flex: 1, backgroundColor: "transparent" },
  content: { paddingHorizontal: 20, paddingTop: 14, paddingBottom: 118 },
  header: {
    flexDirection: "row",
    justifyContent: "space-between",
    alignItems: "center",
    marginBottom: 14,
  },
  eyebrow: {
    color: COLORS.muted,
    fontSize: 10,
    fontWeight: "700",
    letterSpacing: 2.2,
    marginBottom: 2,
  },
  title: {
    color: COLORS.ink,
    fontSize: 26,
    fontWeight: "900",
    letterSpacing: 1.2,
  },
  statusPill: {
    flexDirection: "row",
    alignItems: "center",
    gap: 6,
    paddingHorizontal: 12,
    paddingVertical: 7,
    borderRadius: 999,
    borderWidth: 1,
  },
  dot: { width: 7, height: 7, borderRadius: 4 },
  statusText: { color: COLORS.ink, fontSize: 10, fontWeight: "800", letterSpacing: 1.2 },
  stageCard: {
    borderRadius: 28,
    overflow: "hidden",
    borderWidth: 1,
    borderColor: COLORS.hairline,
    backgroundColor: COLORS.surface,
    marginBottom: 14,
  },
  stageHint: {
    position: "absolute",
    top: 14,
    left: 16,
    color: COLORS.muted,
    fontSize: 9,
    fontWeight: "700",
    letterSpacing: 1.6,
  },
  chipRow: {
    flexDirection: "row",
    justifyContent: "center",
    gap: 8,
    paddingBottom: 14,
  },
  chip: {
    paddingHorizontal: 14,
    paddingVertical: 7,
    borderRadius: 999,
    borderWidth: 1,
    borderColor: COLORS.hairlineBright,
    backgroundColor: "rgba(5,6,8,0.65)",
  },
  chipText: { color: COLORS.inkSoft, fontSize: 10, fontWeight: "800", letterSpacing: 1.4 },
  chipTextActive: { color: COLORS.void },
  actionRow: { flexDirection: "row", gap: 10, marginBottom: 10 },
  primaryBtn: {
    flex: 1.5,
    paddingVertical: 15,
    borderRadius: 16,
    alignItems: "center",
  },
  primaryBtnText: { color: COLORS.void, fontSize: 12, fontWeight: "900", letterSpacing: 1.6 },
  secondaryBtn: {
    flex: 1,
    paddingVertical: 15,
    borderRadius: 16,
    alignItems: "center",
    borderWidth: 1,
    borderColor: COLORS.hairlineBright,
    backgroundColor: COLORS.glass,
  },
  secondaryBtnText: { color: COLORS.ink, fontSize: 12, fontWeight: "800", letterSpacing: 1.6 },
  feedback: {
    color: COLORS.mint,
    fontSize: 11,
    fontWeight: "600",
    letterSpacing: 0.4,
    textAlign: "center",
    marginBottom: 12,
  },
  bentoGrid: { gap: 10, marginTop: 4 },
  bentoRow: { flexDirection: "row", gap: 10 },
  bentoCard: {
    flex: 1,
    borderRadius: 20,
    padding: 16,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    backgroundColor: COLORS.glass,
  },
  bentoWide: { width: "100%" },
  cardLabel: {
    color: COLORS.muted,
    fontSize: 10,
    fontWeight: "700",
    letterSpacing: 1.8,
    marginBottom: 6,
  },
  rowBetween: { flexDirection: "row", justifyContent: "space-between", alignItems: "flex-end" },
  metricHero: { color: COLORS.ink, fontSize: 38, fontWeight: "900", letterSpacing: -1 },
  metricUnit: { fontSize: 20, fontWeight: "800" },
  metricVal: { color: COLORS.ink, fontSize: 17, fontWeight: "800", marginBottom: 2 },
  metricSub: { color: COLORS.muted, fontSize: 11, fontWeight: "600" },
  barTrack: {
    height: 4,
    borderRadius: 2,
    backgroundColor: "rgba(255,255,255,0.08)",
    marginTop: 10,
    overflow: "hidden",
  },
  barFill: { height: 4, borderRadius: 2 },
});
