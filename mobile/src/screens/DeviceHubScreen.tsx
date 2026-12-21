import React from "react";
import {
  ScrollView,
  StyleSheet,
  Text,
  TouchableOpacity,
  View,
} from "react-native";
import { Ionicons } from "@expo/vector-icons";
import * as Haptics from "expo-haptics";
import { WatchScene3D } from "../components/WatchScene3D";
import { SettingsGroup, SettingsRow, WatchFaceThumb } from "../components/UiKit";
import { OnlineDial, resolveDialCatalogMeta } from "../cloud/fitbeingCloud";
import { DeviceInfo, WatchDialInfo } from "../protocol/creekProto";
import { COLORS, DIAL_PALETTES } from "../theme";

export type RouteKey =
  | "hub"
  | "faces"
  | "firmware"
  | "manual"
  | "general"
  | "notifications"
  | "focus"
  | "reminders"
  | "display"
  | "appmenu"
  | "quickcards"
  | "crown"
  | "contacts"
  | "language"
  | "weather"
  | "health"
  | "workouts"
  | "calling"
  | "worldclock"
  | "alarms"
  | "diagnostics"
  | "lab";

interface DeviceHubScreenProps {
  watchName: string;
  accentColor: string;
  deviceInfo: DeviceInfo;
  dials: WatchDialInfo[];
  activeDial: string;
  githubDials: OnlineDial[];
  onlineDials: OnlineDial[];
  connected: boolean;
  simMode: boolean;
  exploded: boolean;
  pulseTrigger: number;
  agpsUpdatedText: string;
  statusMsg: string;
  cloudEmail: string | null;
  onOpenAuth: () => void;
  onNavigate: (route: RouteKey) => void;
  onOpenConnect: () => void;
  onSyncAll: () => void;
  onToggleExplode: () => void;
  onSelectDial: (name: string) => void;
  onUpdateAgps: () => void;
  onFindWatch: () => void;
}

export function DeviceHubScreen({
  watchName,
  accentColor,
  deviceInfo,
  dials,
  activeDial,
  githubDials,
  onlineDials,
  connected,
  simMode,
  exploded,
  pulseTrigger,
  agpsUpdatedText,
  statusMsg,
  cloudEmail,
  onOpenAuth,
  onNavigate,
  onOpenConnect,
  onSyncAll,
  onToggleExplode,
  onSelectDial,
  onUpdateAgps,
  onFindWatch,
}: DeviceHubScreenProps) {
  const tap = (fn: () => void) => {
    Haptics.selectionAsync().catch(() => {});
    fn();
  };

  return (
    <View style={styles.root}>
      {/* Top minimal chrome */}
      <View style={styles.topBar}>
        <TouchableOpacity
          activeOpacity={0.75}
          onPress={() => tap(onOpenAuth)}
          style={styles.authPill}
        >
          <Ionicons
            name={cloudEmail ? "checkmark-circle" : "person-circle-outline"}
            size={cloudEmail ? 16 : 18}
            color={cloudEmail ? COLORS.green : COLORS.ink}
          />
          <Text style={styles.authPillText} numberOfLines={1}>
            {cloudEmail ? cloudEmail.split("@")[0] : "Sign In"}
          </Text>
        </TouchableOpacity>
        <View style={styles.topRight}>
          <TouchableOpacity
            activeOpacity={0.7}
            onPress={() => tap(onOpenConnect)}
            style={styles.circleBtn}
          >
            <Ionicons name="add" size={22} color={COLORS.ink} />
          </TouchableOpacity>
          <TouchableOpacity
            activeOpacity={0.7}
            onPress={() => tap(onSyncAll)}
            style={styles.circleBtn}
          >
            <Ionicons name="swap-horizontal" size={19} color={COLORS.ink} />
          </TouchableOpacity>
        </View>
      </View>

      <ScrollView
        style={styles.scroll}
        contentContainerStyle={styles.content}
        showsVerticalScrollIndicator={false}
      >
        {/* Seamless Studio-Lit 3D Watch Hero */}
        <View style={styles.heroWrap}>
          <WatchScene3D
            accentColor={accentColor}
            explodedMode={exploded}
            pulseTrigger={pulseTrigger}
            height={260}
          />
          <TouchableOpacity
            activeOpacity={0.75}
            onPress={() => tap(onToggleExplode)}
            style={[
              styles.explodePill,
              exploded && { backgroundColor: "rgba(255,255,255,0.16)" },
            ]}
          >
            <Ionicons
              name={exploded ? "layers" : "layers-outline"}
              size={14}
              color={exploded ? COLORS.ink : COLORS.inkSecondary}
            />
            <Text style={styles.explodeText}>{exploded ? "Assemble" : "Explode"}</Text>
          </TouchableOpacity>
        </View>

        {/* Watch Name & Connection Status */}
        <TouchableOpacity
          activeOpacity={0.7}
          onPress={() => tap(onOpenConnect)}
          style={styles.identityWrap}
        >
          <Text style={styles.watchName}>{watchName}</Text>
          <View style={styles.statusRow}>
            <View
              style={[
                styles.statusDot,
                { backgroundColor: connected ? COLORS.green : COLORS.amber },
              ]}
            />
            <Text style={styles.statusLabel}>
              {connected ? "Connected" : simMode ? "Sim Mode" : "Disconnected"}
            </Text>
            <Text style={styles.sep}>|</Text>
            <View style={styles.battBadge}>
              <Ionicons name="flash" size={10} color={COLORS.green} />
            </View>
            <Text style={styles.statusLabel}>{deviceInfo.batteryPct}%</Text>
          </View>
          {statusMsg ? <Text style={styles.toast}>{statusMsg}</Text> : null}
        </TouchableOpacity>

        {/* My Faces Card */}
        <View style={styles.myFacesCard}>
          <TouchableOpacity
            activeOpacity={0.7}
            onPress={() => tap(() => onNavigate("faces"))}
            style={styles.myFacesHeader}
          >
            <View style={styles.myFacesTitleRow}>
              <View style={[styles.iconBadge, { backgroundColor: COLORS.orange }]}>
                <Ionicons name="watch-outline" size={17} color="#FFFFFF" />
              </View>
              <Text style={styles.myFacesTitle}>My Faces</Text>
            </View>
            <Ionicons name="chevron-forward" size={18} color={COLORS.inkMuted} />
          </TouchableOpacity>
          <ScrollView
            horizontal
            showsHorizontalScrollIndicator={false}
            contentContainerStyle={styles.facesRow}
          >
            {dials.map((d) => {
              const resolved = resolveDialCatalogMeta(d.name, githubDials, onlineDials);
              const isActive = d.name === activeDial;
              const label =
                resolved?.label ?? DIAL_PALETTES[d.name]?.label ?? d.name.replace(/\.bin$/i, "");
              return (
                <View key={d.name} style={{ alignItems: "center", width: 96 }}>
                  <WatchFaceThumb
                    name={d.name}
                    previewUrl={resolved?.previewUrl}
                    size={96}
                    active={isActive}
                    onPress={() => onSelectDial(d.name)}
                  />
                  <Text
                    style={{
                      width: 96,
                      fontSize: 11,
                      fontWeight: isActive ? "600" : "500",
                      color: isActive ? COLORS.ink : COLORS.inkSecondary,
                      textAlign: "center",
                      marginTop: 6,
                    }}
                    numberOfLines={1}
                  >
                    {label}
                  </Text>
                </View>
              );
            })}
          </ScrollView>
        </View>

        {/* Face Gallery */}
        <SettingsGroup>
          <SettingsRow
            icon="storefront-outline"
            iconBg={COLORS.orange}
            title="Face Gallery"
            showChevron
            isLast
            onPress={() => onNavigate("faces")}
          />
        </SettingsGroup>

        {/* Firmware / Manual / General / AGPS */}
        <SettingsGroup>
          <SettingsRow
            icon="arrow-up-circle-outline"
            iconBg={COLORS.grayIcon}
            title="Firmware Upgrade"
            showChevron
            onPress={() => onNavigate("firmware")}
          />
          <SettingsRow
            icon="book-outline"
            iconBg={COLORS.grayIcon}
            title="Product Manual"
            showChevron
            onPress={() => onNavigate("manual")}
          />
          <SettingsRow
            icon="settings-outline"
            iconBg={COLORS.grayIcon}
            title="General"
            showChevron
            onPress={() => onNavigate("general")}
          />
          <SettingsRow
            icon="navigate-outline"
            iconBg={COLORS.grayIcon}
            title="AGPS Update"
            subtitle={`Updated: ${agpsUpdatedText}`}
            isLast
            rightElement={
              <TouchableOpacity
                activeOpacity={0.75}
                onPress={() => tap(onUpdateAgps)}
                style={styles.updatePill}
              >
                <Text style={styles.updatePillText}>Update</Text>
              </TouchableOpacity>
            }
          />
        </SettingsGroup>

        {/* Notifications / Focus / Reminders / Display / Find */}
        <SettingsGroup>
          <SettingsRow
            icon="notifications-outline"
            iconBg="#F43F5E"
            title="Notification and Music Transfer"
            showChevron
            onPress={() => onNavigate("notifications")}
          />
          <SettingsRow
            icon="moon-outline"
            iconBg="#A78BFA"
            title="Focus"
            showChevron
            onPress={() => onNavigate("focus")}
          />
          <SettingsRow
            icon="chatbubble-ellipses-outline"
            iconBg={COLORS.blue}
            title="Reminders"
            showChevron
            onPress={() => onNavigate("reminders")}
          />
          <SettingsRow
            icon="sunny-outline"
            iconBg="#0EA5E9"
            title="Display & Brightness"
            showChevron
            onPress={() => onNavigate("display")}
          />
          <SettingsRow
            icon="layers-outline"
            iconBg="#6366F1"
            title="Quick Cards"
            subtitle="Swipe widgets (0x001a)"
            showChevron
            onPress={() => onNavigate("quickcards")}
          />
          <SettingsRow
            icon="radio-button-on-outline"
            iconBg={COLORS.orange}
            title="Crown & Side Button"
            subtitle="2s long press (0x0023)"
            showChevron
            onPress={() => onNavigate("crown")}
          />
          <SettingsRow
            icon="language-outline"
            iconBg={COLORS.cyan}
            title="Watch Language"
            subtitle="System language (0x0004)"
            showChevron
            onPress={() => onNavigate("language")}
          />
          <SettingsRow
            icon="search-outline"
            iconBg="#2563EB"
            title="Find My Watch"
            showChevron
            isLast
            onPress={onFindWatch}
          />
        </SettingsGroup>

        {/* Calling / Weather / Health / Workouts / SOS / World Clock / Alarms */}
        <SettingsGroup>
          <SettingsRow
            icon="call-outline"
            iconBg={COLORS.green}
            title="Bluetooth Calling"
            showChevron
            onPress={() => onNavigate("calling")}
          />
          <SettingsRow
            icon="people-outline"
            iconBg={COLORS.red}
            title="Contacts & SOS"
            subtitle="0x001c · 0x001f"
            showChevron
            onPress={() => onNavigate("contacts")}
          />
          <SettingsRow
            icon="partly-sunny-outline"
            iconBg="#0EA5E9"
            title="Weather"
            showChevron
            onPress={() => onNavigate("weather")}
          />
          <SettingsRow
            icon="heart-outline"
            iconBg="#EF4444"
            title="Health Data Measurements"
            showChevron
            onPress={() => onNavigate("health")}
          />
          <SettingsRow
            icon="walk-outline"
            iconBg="#22C55E"
            title="Workouts"
            showChevron
            onPress={() => onNavigate("workouts")}
          />
          <SettingsRow
            icon="globe-outline"
            iconBg={COLORS.amber}
            title="World Clock"
            showChevron
            onPress={() => onNavigate("worldclock")}
          />
          <SettingsRow
            icon="alarm-outline"
            iconBg="#F59E0B"
            title="Alarms"
            showChevron
            isLast
            onPress={() => onNavigate("alarms")}
          />
        </SettingsGroup>
      </ScrollView>
    </View>
  );
}

const styles = StyleSheet.create({
  root: { flex: 1, backgroundColor: COLORS.bg },
  topBar: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    paddingHorizontal: 16,
    paddingTop: 6,
    paddingBottom: 2,
    zIndex: 10,
  },
  topLeft: { width: 40 },
  authPill: {
    flexDirection: "row",
    alignItems: "center",
    gap: 6,
    height: 36,
    maxWidth: 160,
    paddingHorizontal: 12,
    borderRadius: 18,
    backgroundColor: "rgba(255,255,255,0.08)",
  },
  authPillText: {
    color: COLORS.ink,
    fontSize: 13,
    fontWeight: "600",
  },
  topRight: { flexDirection: "row", gap: 10 },
  circleBtn: {
    width: 38,
    height: 38,
    borderRadius: 19,
    backgroundColor: "rgba(255,255,255,0.08)",
    alignItems: "center",
    justifyContent: "center",
  },
  scroll: { flex: 1 },
  content: { paddingHorizontal: 16, paddingBottom: 38 },
  heroWrap: {
    alignItems: "center",
    justifyContent: "center",
    marginTop: -12,
    marginBottom: 4,
  },
  explodePill: {
    position: "absolute",
    right: 8,
    bottom: 10,
    flexDirection: "row",
    alignItems: "center",
    gap: 5,
    paddingHorizontal: 10,
    paddingVertical: 6,
    borderRadius: 999,
    backgroundColor: "rgba(255,255,255,0.07)",
  },
  explodeText: {
    color: COLORS.inkSecondary,
    fontSize: 11,
    fontWeight: "600",
  },
  identityWrap: {
    alignItems: "center",
    marginBottom: 22,
  },
  watchName: {
    color: COLORS.ink,
    fontSize: 22,
    fontWeight: "700",
    letterSpacing: -0.2,
    marginBottom: 6,
  },
  statusRow: {
    flexDirection: "row",
    alignItems: "center",
    gap: 6,
  },
  statusDot: { width: 8, height: 8, borderRadius: 4 },
  statusLabel: { color: COLORS.inkSecondary, fontSize: 13, fontWeight: "500" },
  sep: { color: "rgba(255,255,255,0.2)", marginHorizontal: 4 },
  battBadge: {
    width: 18,
    height: 18,
    borderRadius: 9,
    borderWidth: 1.4,
    borderColor: COLORS.green,
    alignItems: "center",
    justifyContent: "center",
  },
  toast: {
    color: COLORS.green,
    fontSize: 12,
    fontWeight: "500",
    marginTop: 8,
  },
  myFacesCard: {
    backgroundColor: COLORS.card,
    borderRadius: 18,
    paddingVertical: 14,
    marginBottom: 16,
  },
  myFacesHeader: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    paddingHorizontal: 14,
    marginBottom: 14,
  },
  myFacesTitleRow: { flexDirection: "row", alignItems: "center" },
  iconBadge: {
    width: 30,
    height: 30,
    borderRadius: 15,
    alignItems: "center",
    justifyContent: "center",
    marginRight: 13,
  },
  myFacesTitle: { color: COLORS.ink, fontSize: 16, fontWeight: "500" },
  facesRow: { paddingHorizontal: 14, gap: 12 },
  updatePill: {
    backgroundColor: "rgba(59,130,246,0.16)",
    paddingHorizontal: 16,
    paddingVertical: 7,
    borderRadius: 999,
  },
  updatePillText: {
    color: "#60A5FA",
    fontSize: 13,
    fontWeight: "600",
  },
});
