import React, { useState } from "react";
import { ScrollView, StyleSheet, Switch, Text, TouchableOpacity, View } from "react-native";
import { LinearGradient } from "expo-linear-gradient";
import * as Haptics from "expo-haptics";
import { VitalsScene3D } from "../components/VitalsScene3D";
import { UserGoals } from "../protocol/creekProto";
import { COLORS } from "../theme";

interface VitalsScreenProps {
  goals: UserGoals;
  accentColor: string;
  pulseTrigger: number;
  onRefreshGoals: () => void;
  onSetAlarm: (opts: { hour: number; minute: number; enabled: boolean }) => void;
  onSetDisturb: (opts: {
    enabled: boolean;
    startHour: number;
    startMinute: number;
    endHour: number;
    endMinute: number;
  }) => void;
}

export function VitalsScreen({
  goals,
  accentColor,
  pulseTrigger,
  onRefreshGoals,
  onSetAlarm,
  onSetDisturb,
}: VitalsScreenProps) {
  const [alarmHour, setAlarmHour] = useState(7);
  const [alarmMinute, setAlarmMinute] = useState(30);
  const [alarmOn, setAlarmOn] = useState(true);
  const [dndOn, setDndOn] = useState(true);

  const tap = (fn: () => void) => {
    Haptics.selectionAsync().catch(() => {});
    fn();
  };

  const pad = (n: number) => String(n).padStart(2, "0");

  return (
    <ScrollView
      style={styles.root}
      contentContainerStyle={styles.content}
      showsVerticalScrollIndicator={false}
    >
      <View style={styles.header}>
        <View>
          <Text style={styles.eyebrow}>BIOMETRICS & SCHEDULE</Text>
          <Text style={styles.title}>
            VITALS <Text style={{ color: accentColor }}>RINGS</Text>
          </Text>
        </View>
        <TouchableOpacity
          activeOpacity={0.8}
          onPress={() => tap(onRefreshGoals)}
          style={[styles.syncBtn, { borderColor: accentColor }]}
        >
          <Text style={[styles.syncText, { color: accentColor }]}>SYNC</Text>
        </TouchableOpacity>
      </View>

      {/* Interactive 3D Goal Rings */}
      <View style={styles.stageCard}>
        <LinearGradient
          colors={[`${accentColor}1E`, "rgba(12,14,19,0.2)", "rgba(5,6,8,0.9)"]}
          style={StyleSheet.absoluteFill}
        />
        <VitalsScene3D accentColor={accentColor} pulseTrigger={pulseTrigger} height={240} />
        <Text style={styles.stageHint}>DRAG RINGS · TAP TO PULSE</Text>
      </View>

      {/* Goal Metric Pills (from 0x0003) */}
      <View style={styles.grid}>
        <View style={styles.row}>
          <View style={styles.metricCard}>
            <Text style={[styles.metricDot, { color: COLORS.mint }]}>● STEPS GOAL</Text>
            <Text style={styles.metricVal}>{goals.steps.toLocaleString()}</Text>
            <Text style={styles.metricSub}>{goals.exerciseMin} min active</Text>
          </View>
          <View style={styles.metricCard}>
            <Text style={[styles.metricDot, { color: COLORS.coral }]}>● CALORIES</Text>
            <Text style={styles.metricVal}>{goals.calories} kcal</Text>
            <Text style={styles.metricSub}>daily target</Text>
          </View>
        </View>
        <View style={styles.row}>
          <View style={styles.metricCard}>
            <Text style={[styles.metricDot, { color: COLORS.cyan }]}>● DISTANCE</Text>
            <Text style={styles.metricVal}>{(goals.distanceM / 1000).toFixed(1)} km</Text>
            <Text style={styles.metricSub}>{goals.distanceM} m</Text>
          </View>
          <View style={styles.metricCard}>
            <Text style={[styles.metricDot, { color: COLORS.amber }]}>● SLEEP</Text>
            <Text style={styles.metricVal}>{goals.sleepHours} hrs</Text>
            <Text style={styles.metricSub}>nightly target</Text>
          </View>
        </View>
      </View>

      {/* Alarm Setter Card (0x0007) */}
      <Text style={styles.sectionTitle}>WATCH ALARM · 0x0007</Text>
      <View style={styles.card}>
        <View style={styles.rowBetween}>
          <Text style={styles.alarmTime}>
            {pad(alarmHour)}
            <Text style={{ color: accentColor }}>:</Text>
            {pad(alarmMinute)}
          </Text>
          <Switch
            value={alarmOn}
            onValueChange={setAlarmOn}
            trackColor={{ false: "#22252E", true: accentColor }}
            thumbColor={COLORS.ink}
          />
        </View>
        <View style={styles.stepperRow}>
          <TouchableOpacity
            onPress={() => tap(() => setAlarmHour((h) => (h + 23) % 24))}
            style={styles.stepBtn}
          >
            <Text style={styles.stepText}>−H</Text>
          </TouchableOpacity>
          <TouchableOpacity
            onPress={() => tap(() => setAlarmHour((h) => (h + 1) % 24))}
            style={styles.stepBtn}
          >
            <Text style={styles.stepText}>+H</Text>
          </TouchableOpacity>
          <TouchableOpacity
            onPress={() => tap(() => setAlarmMinute((m) => (m + 55) % 60))}
            style={styles.stepBtn}
          >
            <Text style={styles.stepText}>−5M</Text>
          </TouchableOpacity>
          <TouchableOpacity
            onPress={() => tap(() => setAlarmMinute((m) => (m + 5) % 60))}
            style={styles.stepBtn}
          >
            <Text style={styles.stepText}>+5M</Text>
          </TouchableOpacity>
        </View>
        <TouchableOpacity
          activeOpacity={0.82}
          onPress={() =>
            tap(() => onSetAlarm({ hour: alarmHour, minute: alarmMinute, enabled: alarmOn }))
          }
          style={[styles.applyBtn, { backgroundColor: accentColor }]}
        >
          <Text style={styles.applyText}>SET ALARM (0x0007)</Text>
        </TouchableOpacity>
      </View>

      {/* Do Not Disturb Card (0x0008) */}
      <Text style={styles.sectionTitle}>DO NOT DISTURB · 0x0008</Text>
      <View style={styles.card}>
        <View style={styles.rowBetween}>
          <View>
            <Text style={styles.cardTitle}>Quiet Schedule</Text>
            <Text style={styles.cardSub}>23:00 → 07:00 daily</Text>
          </View>
          <Switch
            value={dndOn}
            onValueChange={setDndOn}
            trackColor={{ false: "#22252E", true: accentColor }}
            thumbColor={COLORS.ink}
          />
        </View>
        <TouchableOpacity
          activeOpacity={0.82}
          onPress={() =>
            tap(() =>
              onSetDisturb({
                enabled: dndOn,
                startHour: 23,
                startMinute: 0,
                endHour: 7,
                endMinute: 0,
              })
            )
          }
          style={[styles.applyBtn, { backgroundColor: COLORS.glassStrong, borderWidth: 1, borderColor: COLORS.hairlineBright }]}
        >
          <Text style={[styles.applyText, { color: COLORS.ink }]}>APPLY DND (0x0008)</Text>
        </TouchableOpacity>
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
  eyebrow: { color: COLORS.muted, fontSize: 10, fontWeight: "700", letterSpacing: 2.2 },
  title: { color: COLORS.ink, fontSize: 26, fontWeight: "900", letterSpacing: 1 },
  syncBtn: {
    paddingHorizontal: 14,
    paddingVertical: 8,
    borderRadius: 999,
    borderWidth: 1,
    backgroundColor: COLORS.glass,
  },
  syncText: { fontSize: 10, fontWeight: "900", letterSpacing: 1.4 },
  stageCard: {
    borderRadius: 26,
    overflow: "hidden",
    borderWidth: 1,
    borderColor: COLORS.hairline,
    backgroundColor: COLORS.surface,
    marginBottom: 12,
  },
  stageHint: {
    position: "absolute",
    top: 12,
    left: 16,
    color: COLORS.muted,
    fontSize: 9,
    fontWeight: "700",
    letterSpacing: 1.6,
  },
  grid: { gap: 10, marginBottom: 18 },
  row: { flexDirection: "row", gap: 10 },
  metricCard: {
    flex: 1,
    borderRadius: 18,
    padding: 14,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    backgroundColor: COLORS.glass,
  },
  metricDot: { fontSize: 9, fontWeight: "800", letterSpacing: 1.4, marginBottom: 4 },
  metricVal: { color: COLORS.ink, fontSize: 20, fontWeight: "900" },
  metricSub: { color: COLORS.muted, fontSize: 10, fontWeight: "600", marginTop: 2 },
  sectionTitle: {
    color: COLORS.muted,
    fontSize: 10,
    fontWeight: "800",
    letterSpacing: 1.8,
    marginBottom: 8,
  },
  card: {
    borderRadius: 22,
    padding: 18,
    borderWidth: 1,
    borderColor: COLORS.hairline,
    backgroundColor: COLORS.glass,
    marginBottom: 16,
  },
  rowBetween: { flexDirection: "row", justifyContent: "space-between", alignItems: "center" },
  alarmTime: { color: COLORS.ink, fontSize: 34, fontWeight: "900", letterSpacing: 2 },
  stepperRow: { flexDirection: "row", gap: 8, marginTop: 12 },
  stepBtn: {
    flex: 1,
    paddingVertical: 10,
    borderRadius: 12,
    borderWidth: 1,
    borderColor: COLORS.hairlineBright,
    backgroundColor: COLORS.glassStrong,
    alignItems: "center",
  },
  stepText: { color: COLORS.ink, fontSize: 12, fontWeight: "800" },
  cardTitle: { color: COLORS.ink, fontSize: 15, fontWeight: "800" },
  cardSub: { color: COLORS.muted, fontSize: 11, marginTop: 2 },
  applyBtn: {
    marginTop: 14,
    paddingVertical: 14,
    borderRadius: 14,
    alignItems: "center",
  },
  applyText: { color: COLORS.void, fontSize: 11, fontWeight: "900", letterSpacing: 1.5 },
});
