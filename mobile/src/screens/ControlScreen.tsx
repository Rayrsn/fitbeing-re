import React, { useState } from "react";
import { ScrollView, StyleSheet, Switch, Text, TouchableOpacity, View } from "react-native";
import { LinearGradient } from "expo-linear-gradient";
import * as Haptics from "expo-haptics";
import { ScreenSettings, WatchDialInfo } from "../protocol/creekProto";
import { COLORS, DIAL_PALETTES } from "../theme";

interface ControlScreenProps {
  dials: WatchDialInfo[];
  activeDial: string;
  accentColor: string;
  screen: ScreenSettings;
  onSelectDial: (name: string) => void;
  onApplyScreen: (s: ScreenSettings) => void;
  onSendNotify: () => void;
  onPushWeather: () => void;
}

const TIMEOUTS = [5, 7, 10, 15];

export function ControlScreen({
  dials,
  activeDial,
  accentColor,
  screen,
  onSelectDial,
  onApplyScreen,
  onSendNotify,
  onPushWeather,
}: ControlScreenProps) {
  const [draft, setDraft] = useState<ScreenSettings>(screen);

  const tap = (fn: () => void) => {
    Haptics.selectionAsync().catch(() => {});
    fn();
  };

  const adjustLevel = (delta: number) => {
    setDraft((prev) => ({
      ...prev,
      level: Math.max(5, Math.min(100, prev.level + delta)),
    }));
  };

  return (
    <ScrollView
      style={styles.root}
      contentContainerStyle={styles.content}
      showsVerticalScrollIndicator={false}
    >
      <Text style={styles.eyebrow}>HARDWARE & FACES</Text>
      <Text style={styles.title}>
        CONTROL <Text style={{ color: accentColor }}>DECK</Text>
      </Text>

      {/* Watch Face Carousel */}
      <Text style={styles.sectionTitle}>INSTALLED WATCH FACES · 0x0016</Text>
      <ScrollView
        horizontal
        showsHorizontalScrollIndicator={false}
        contentContainerStyle={styles.carousel}
      >
        {dials.map((d) => {
          const meta = DIAL_PALETTES[d.name] ?? {
            label: d.name.replace(".bin", ""),
            accent: COLORS.mint,
            secondary: COLORS.violet,
            tag: "DIAL",
          };
          const isActive = d.name === activeDial;
          return (
            <TouchableOpacity
              key={d.name}
              activeOpacity={0.82}
              onPress={() => tap(() => onSelectDial(d.name))}
              style={[
                styles.dialCard,
                { borderColor: isActive ? meta.accent : COLORS.hairline },
              ]}
            >
              <LinearGradient
                colors={[`${meta.accent}35`, `${meta.secondary}12`, COLORS.surface]}
                style={StyleSheet.absoluteFill}
              />
              <View style={[styles.dialOrb, { borderColor: meta.accent }]}>
                <View style={[styles.dialCore, { backgroundColor: meta.accent }]} />
              </View>
              <Text style={styles.dialTag}>{isActive ? "ACTIVE" : meta.tag}</Text>
              <Text style={styles.dialLabel} numberOfLines={1}>
                {meta.label}
              </Text>
              <Text style={styles.dialSize}>{Math.round(d.sizeBytes / 1024)} KB</Text>
            </TouchableOpacity>
          );
        })}
      </ScrollView>

      {/* Screen Settings Card */}
      <Text style={styles.sectionTitle}>DISPLAY ENGINE · 0x0009</Text>
      <View style={styles.card}>
        <View style={styles.rowBetween}>
          <View>
            <Text style={styles.cardTitle}>Brightness</Text>
            <Text style={styles.cardSub}>Current draft level</Text>
          </View>
          <View style={styles.stepper}>
            <TouchableOpacity onPress={() => tap(() => adjustLevel(-10))} style={styles.stepBtn}>
              <Text style={styles.stepText}>−</Text>
            </TouchableOpacity>
            <Text style={[styles.stepVal, { color: accentColor }]}>{draft.level}%</Text>
            <TouchableOpacity onPress={() => tap(() => adjustLevel(10))} style={styles.stepBtn}>
              <Text style={styles.stepText}>+</Text>
            </TouchableOpacity>
          </View>
        </View>

        <View style={styles.divider} />

        <Text style={styles.cardTitle}>Screen Timeout</Text>
        <View style={styles.timeoutRow}>
          {TIMEOUTS.map((sec) => {
            const active = draft.showInterval === sec;
            return (
              <TouchableOpacity
                key={sec}
                onPress={() => tap(() => setDraft((p) => ({ ...p, showInterval: sec })))}
                style={[
                  styles.timeoutChip,
                  active && { backgroundColor: accentColor, borderColor: accentColor },
                ]}
              >
                <Text style={[styles.timeoutText, active && { color: COLORS.void }]}>
                  {sec}s
                </Text>
              </TouchableOpacity>
            );
          })}
        </View>

        <View style={styles.divider} />

        <View style={styles.rowBetween}>
          <View>
            <Text style={styles.cardTitle}>Wake on Wrist Raise</Text>
            <Text style={styles.cardSub}>Motion gesture trigger</Text>
          </View>
          <Switch
            value={draft.raiseWrist}
            onValueChange={(v) => setDraft((p) => ({ ...p, raiseWrist: v }))}
            trackColor={{ false: "#22252E", true: accentColor }}
            thumbColor={COLORS.ink}
          />
        </View>

        <View style={styles.divider} />

        <View style={styles.rowBetween}>
          <View>
            <Text style={styles.cardTitle}>Always-On Display</Text>
            <Text style={styles.cardSub}>Low-power standby face</Text>
          </View>
          <Switch
            value={draft.aodSwitch}
            onValueChange={(v) => setDraft((p) => ({ ...p, aodSwitch: v }))}
            trackColor={{ false: "#22252E", true: accentColor }}
            thumbColor={COLORS.ink}
          />
        </View>

        <TouchableOpacity
          activeOpacity={0.82}
          onPress={() => tap(() => onApplyScreen(draft))}
          style={[styles.applyBtn, { backgroundColor: accentColor }]}
        >
          <Text style={styles.applyText}>APPLY TO WATCH (0x0009)</Text>
        </TouchableOpacity>
      </View>

      {/* Quick Pushes */}
      <Text style={styles.sectionTitle}>QUICK PUSHES</Text>
      <View style={styles.pushRow}>
        <TouchableOpacity
          activeOpacity={0.82}
          onPress={() => tap(onSendNotify)}
          style={styles.pushCard}
        >
          <Text style={styles.pushCmd}>0x0113</Text>
          <Text style={styles.pushTitle}>Test Alert</Text>
          <Text style={styles.cardSub}>Push notification</Text>
        </TouchableOpacity>
        <TouchableOpacity
          activeOpacity={0.82}
          onPress={() => tap(onPushWeather)}
          style={styles.pushCard}
        >
          <Text style={styles.pushCmd}>0x0012</Text>
          <Text style={styles.pushTitle}>Weather</Text>
          <Text style={styles.cardSub}>22°C Sunny push</Text>
        </TouchableOpacity>
      </View>
    </ScrollView>
  );
}

const styles = StyleSheet.create({
  root: { flex: 1, backgroundColor: "transparent" },
  content: { paddingHorizontal: 20, paddingTop: 14, paddingBottom: 118 },
  eyebrow: { color: COLORS.muted, fontSize: 10, fontWeight: "700", letterSpacing: 2.2 },
  title: { color: COLORS.ink, fontSize: 26, fontWeight: "900", letterSpacing: 1, marginBottom: 18 },
  sectionTitle: {
    color: COLORS.muted,
    fontSize: 10,
    fontWeight: "800",
    letterSpacing: 1.8,
    marginBottom: 10,
    marginTop: 6,
  },
  carousel: { gap: 12, paddingRight: 16, marginBottom: 18 },
  dialCard: {
    width: 144,
    height: 170,
    borderRadius: 22,
    borderWidth: 1.2,
    overflow: "hidden",
    padding: 14,
    justifyContent: "space-between",
    backgroundColor: COLORS.surface,
  },
  dialOrb: {
    width: 52,
    height: 52,
    borderRadius: 26,
    borderWidth: 2,
    alignItems: "center",
    justifyContent: "center",
  },
  dialCore: { width: 16, height: 16, borderRadius: 8 },
  dialTag: { color: COLORS.inkSoft, fontSize: 9, fontWeight: "800", letterSpacing: 1.5 },
  dialLabel: { color: COLORS.ink, fontSize: 14, fontWeight: "800" },
  dialSize: { color: COLORS.muted, fontSize: 10, fontWeight: "600" },
  card: {
    borderRadius: 24,
    padding: 18,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    backgroundColor: COLORS.glass,
    marginBottom: 18,
  },
  rowBetween: { flexDirection: "row", justifyContent: "space-between", alignItems: "center" },
  cardTitle: { color: COLORS.ink, fontSize: 14, fontWeight: "700" },
  cardSub: { color: COLORS.muted, fontSize: 11, marginTop: 2 },
  divider: { height: 1, backgroundColor: COLORS.hairline, marginVertical: 14 },
  stepper: { flexDirection: "row", alignItems: "center", gap: 12 },
  stepBtn: {
    width: 34,
    height: 34,
    borderRadius: 12,
    borderWidth: 1,
    borderColor: COLORS.hairlineBright,
    alignItems: "center",
    justifyContent: "center",
    backgroundColor: COLORS.glassStrong,
  },
  stepText: { color: COLORS.ink, fontSize: 18, fontWeight: "700" },
  stepVal: { fontSize: 16, fontWeight: "900", width: 46, textAlign: "center" },
  timeoutRow: { flexDirection: "row", gap: 8, marginTop: 10 },
  timeoutChip: {
    flex: 1,
    paddingVertical: 10,
    borderRadius: 12,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    alignItems: "center",
  },
  timeoutText: { color: COLORS.inkSoft, fontSize: 12, fontWeight: "800" },
  applyBtn: {
    marginTop: 18,
    paddingVertical: 15,
    borderRadius: 16,
    alignItems: "center",
  },
  applyText: { color: COLORS.void, fontSize: 12, fontWeight: "900", letterSpacing: 1.4 },
  pushRow: { flexDirection: "row", gap: 12 },
  pushCard: {
    flex: 1,
    borderRadius: 20,
    padding: 16,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    backgroundColor: COLORS.glass,
  },
  pushCmd: { color: COLORS.cyan, fontSize: 10, fontWeight: "800", letterSpacing: 1.5, marginBottom: 4 },
  pushTitle: { color: COLORS.ink, fontSize: 16, fontWeight: "800" },
});
