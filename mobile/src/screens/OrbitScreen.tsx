import React, { useState } from "react";
import { StyleSheet, Text, TouchableOpacity, View } from "react-native";
import { LinearGradient } from "expo-linear-gradient";
import * as Haptics from "expo-haptics";
import { FinishKind, Playground3D, RelicKind } from "../components/Playground3D";
import { COLORS } from "../theme";

const RELICS: { id: RelicKind; label: string }[] = [
  { id: "knot", label: "KNOT" },
  { id: "prism", label: "PRISM" },
  { id: "rings", label: "RINGS" },
];

const FINISHES: { id: FinishKind; label: string; color: string }[] = [
  { id: "chrome", label: "CHROME", color: "#D0D8E8" },
  { id: "neon", label: "NEON", color: "#00F5A0" },
  { id: "gold", label: "GOLD", color: "#FFC857" },
  { id: "wire", label: "WIRE", color: "#FF4D8D" },
];

export function OrbitScreen() {
  const [relic, setRelic] = useState<RelicKind>("knot");
  const [finish, setFinish] = useState<FinishKind>("chrome");
  const [burst, setBurst] = useState(0);
  const [implode, setImplode] = useState(0);
  const [velocity, setVelocity] = useState(14);

  const tap = (fn: () => void) => {
    Haptics.impactAsync(Haptics.ImpactFeedbackStyle.Medium).catch(() => {});
    fn();
  };

  return (
    <View style={styles.root}>
      <LinearGradient
        colors={["#090B12", "#050608", "#0B0612"]}
        style={StyleSheet.absoluteFill}
      />

      {/* Full-bleed interactive 3D playground */}
      <Playground3D
        relic={relic}
        finish={finish}
        burstTrigger={burst}
        implodeTrigger={implode}
        onVelocity={setVelocity}
      />

      {/* Floating top HUD */}
      <View style={styles.topHud} pointerEvents="none">
        <View>
          <Text style={styles.eyebrow}>KINETIC 3D TOY</Text>
          <Text style={styles.title}>ORBIT LAB</Text>
        </View>
        <View style={styles.velBox}>
          <Text style={styles.velLabel}>SPIN</Text>
          <Text style={styles.velVal}>{velocity}</Text>
        </View>
      </View>

      {/* Floating bottom controls */}
      <View style={styles.controls}>
        <View style={styles.row}>
          {RELICS.map((r) => {
            const active = relic === r.id;
            return (
              <TouchableOpacity
                key={r.id}
                onPress={() => tap(() => setRelic(r.id))}
                style={[styles.pill, active && styles.pillActive]}
              >
                <Text style={[styles.pillText, active && styles.pillTextActive]}>
                  {r.label}
                </Text>
              </TouchableOpacity>
            );
          })}
        </View>

        <View style={styles.row}>
          {FINISHES.map((f) => {
            const active = finish === f.id;
            return (
              <TouchableOpacity
                key={f.id}
                onPress={() => tap(() => setFinish(f.id))}
                style={[
                  styles.finishPill,
                  active && { borderColor: f.color, backgroundColor: `${f.color}22` },
                ]}
              >
                <View style={[styles.swatch, { backgroundColor: f.color }]} />
                <Text style={styles.finishText}>{f.label}</Text>
              </TouchableOpacity>
            );
          })}
        </View>

        <View style={styles.row}>
          <TouchableOpacity
            activeOpacity={0.8}
            onPress={() => tap(() => setBurst((n) => n + 1))}
            style={[styles.actionBtn, { backgroundColor: COLORS.mint }]}
          >
            <Text style={styles.actionDark}>SCATTER</Text>
          </TouchableOpacity>
          <TouchableOpacity
            activeOpacity={0.8}
            onPress={() => tap(() => setImplode((n) => n + 1))}
            style={[styles.actionBtn, { backgroundColor: COLORS.coral }]}
          >
            <Text style={styles.actionDark}>IMPLODE</Text>
          </TouchableOpacity>
        </View>
      </View>
    </View>
  );
}

const styles = StyleSheet.create({
  root: { flex: 1, backgroundColor: COLORS.void },
  topHud: {
    position: "absolute",
    top: 14,
    left: 20,
    right: 20,
    flexDirection: "row",
    justifyContent: "space-between",
    alignItems: "center",
  },
  eyebrow: { color: COLORS.muted, fontSize: 10, fontWeight: "700", letterSpacing: 2.2 },
  title: { color: COLORS.ink, fontSize: 26, fontWeight: "900", letterSpacing: 1.4 },
  velBox: {
    alignItems: "flex-end",
    paddingHorizontal: 14,
    paddingVertical: 8,
    borderRadius: 16,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    backgroundColor: "rgba(5,6,8,0.65)",
  },
  velLabel: { color: COLORS.muted, fontSize: 9, fontWeight: "800", letterSpacing: 1.8 },
  velVal: { color: COLORS.mint, fontSize: 18, fontWeight: "900" },
  controls: {
    position: "absolute",
    left: 18,
    right: 18,
    bottom: 98,
    gap: 10,
    padding: 14,
    borderRadius: 24,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    backgroundColor: "rgba(10,12,17,0.78)",
  },
  row: { flexDirection: "row", gap: 8 },
  pill: {
    flex: 1,
    paddingVertical: 10,
    borderRadius: 12,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    alignItems: "center",
  },
  pillActive: { backgroundColor: COLORS.ink, borderColor: COLORS.ink },
  pillText: { color: COLORS.inkSoft, fontSize: 11, fontWeight: "800", letterSpacing: 1.4 },
  pillTextActive: { color: COLORS.void },
  finishPill: {
    flex: 1,
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "center",
    gap: 5,
    paddingVertical: 9,
    borderRadius: 12,
    borderWidth: 1,
    borderColor: COLORS.hairline,
  },
  swatch: { width: 8, height: 8, borderRadius: 4 },
  finishText: { color: COLORS.ink, fontSize: 10, fontWeight: "800", letterSpacing: 0.8 },
  actionBtn: {
    flex: 1,
    paddingVertical: 13,
    borderRadius: 14,
    alignItems: "center",
  },
  actionDark: { color: COLORS.void, fontSize: 12, fontWeight: "900", letterSpacing: 1.6 },
});
