import React, { useEffect, useState } from "react";
import {
  ActivityIndicator,
  Alert,
  Image,
  StyleSheet,
  Text,
  TextInput,
  TouchableOpacity,
  View,
} from "react-native";
import Slider from "@react-native-community/slider";
import { Ionicons } from "@expo/vector-icons";
import * as Haptics from "expo-haptics";
import {
  SettingsGroup,
  SettingsRow,
  SubScreenShell,
  WatchFaceThumb,
} from "../components/UiKit";
import {
  CloudSession,
  DEFAULT_GITHUB_DIAL_REPO,
  FirmwareUpdateInfo,
  OnlineDial,
  resolveDialCatalogMeta,
} from "../cloud/fitbeingCloud";
import {
  APP_LIST_NAMES,
  DeviceInfo,
  FocusModeState,
  LogTranType,
  ScreenSettings,
  SensorAlgoVersions,
  SystemAction,
  UserGoals,
  WatchAppListReply,
  WatchDialInfo,
} from "../protocol/creekProto";
import { COLORS, DIAL_PALETTES, WATCH_DEFAULTS } from "../theme";

// ── Display & Brightness (matching real FitBeing recording) ───────────────────

const DURATIONS = [7, 10, 15, 25, 30, 45, 60];

export function DisplayScreen({
  screen,
  onApply,
  onBack,
}: {
  screen: ScreenSettings;
  onApply: (next: ScreenSettings) => void;
  onBack: () => void;
}) {
  const [draft, setDraft] = useState<ScreenSettings>(screen);
  const [nightShift, setNightShift] = useState(true);

  const commit = (next: ScreenSettings) => {
    setDraft(next);
    onApply(next);
  };

  return (
    <SubScreenShell title="Display & Brightness" onBack={onBack}>
      <SettingsGroup>
        <View style={styles.sliderRow}>
          <Ionicons name="sunny-outline" size={18} color={COLORS.inkSecondary} />
          <Slider
            style={styles.slider}
            minimumValue={5}
            maximumValue={100}
            step={1}
            value={draft.level}
            onValueChange={(v) => setDraft((p) => ({ ...p, level: Math.round(v) }))}
            onSlidingComplete={(v) => commit({ ...draft, level: Math.round(v) })}
            minimumTrackTintColor="#FFFFFF"
            maximumTrackTintColor="#333742"
            thumbTintColor="#FFFFFF"
          />
          <Ionicons name="sunny" size={20} color="#FFFFFF" />
        </View>
      </SettingsGroup>

      <SettingsGroup>
        <SettingsRow
          title="Always-on Display"
          switchValue={draft.aodSwitch}
          onSwitchChange={(v) => commit({ ...draft, aodSwitch: v })}
        />
        <SettingsRow
          title="Night Shift"
          subtitle="19:00 – 08:00 auto dim"
          switchValue={nightShift}
          onSwitchChange={setNightShift}
        />
        <SettingsRow
          title="Wake on Wrist Raise"
          switchValue={draft.raiseWrist}
          onSwitchChange={(v) => commit({ ...draft, raiseWrist: v })}
          isLast
        />
      </SettingsGroup>

      <SettingsGroup title="Screen-on Duration">
        {DURATIONS.map((sec, idx) => {
          const selected = draft.showInterval === sec;
          return (
            <SettingsRow
              key={sec}
              title={`${sec}s`}
              isLast={idx === DURATIONS.length - 1}
              onPress={() => commit({ ...draft, showInterval: sec })}
              rightElement={
                selected ? (
                  <Ionicons name="checkmark" size={20} color={COLORS.green} />
                ) : null
              }
            />
          );
        })}
      </SettingsGroup>
    </SubScreenShell>
  );
}

// ── Notifications & Music Transfer ────────────────────────────────────────────

const APP_LIST = [
  { id: "sms", name: "SMS", icon: "chatbubble" as const, bg: "#22C55E" },
  { id: "email", name: "E-mail", icon: "mail" as const, bg: "#3B82F6" },
  { id: "calendar", name: "Calendar", icon: "calendar" as const, bg: "#E5E7EB" },
  { id: "call", name: "Missed call", icon: "call" as const, bg: "#22C55E" },
  { id: "fitbeing", name: "FitBeing", icon: "fitness" as const, bg: "#4B5563" },
  { id: "x", name: "X", icon: "logo-twitter" as const, bg: "#1F2937" },
  { id: "instagram", name: "Instagram", icon: "logo-instagram" as const, bg: "#EC4899" },
  { id: "whatsapp", name: "WhatsApp", icon: "logo-whatsapp" as const, bg: "#16A34A" },
  { id: "other", name: "Other Apps", icon: "notifications" as const, bg: "#2563EB" },
];

export function NotificationsScreen({
  onSendTest,
  onBack,
}: {
  onSendTest: () => void;
  onBack: () => void;
}) {
  const [master, setMaster] = useState(true);
  const [direct, setDirect] = useState(false);
  const [apps, setApps] = useState<Record<string, boolean>>({
    sms: true,
    email: true,
    calendar: true,
    call: true,
    fitbeing: true,
    x: true,
    instagram: true,
    whatsapp: true,
    other: false,
  });

  return (
    <SubScreenShell title="Notification and Music Transfer" onBack={onBack}>
      <SettingsGroup
        footer="Uses verified Creek 0x0113 payload (remindType = 14) matching the official FitBeing app."
      >
        <SettingsRow
          title="Synchronize Mobile Notifications"
          switchValue={master}
          onSwitchChange={setMaster}
        />
        <SettingsRow
          title="Read Message Directly"
          subtitle="Show full incoming message body"
          switchValue={direct}
          onSwitchChange={setDirect}
          isLast
        />
      </SettingsGroup>

      <SettingsGroup>
        {APP_LIST.slice(0, 4).map((app, idx) => (
          <SettingsRow
            key={app.id}
            icon={app.icon}
            iconBg={app.bg}
            title={app.name}
            switchValue={apps[app.id]}
            onSwitchChange={(v) => setApps((p) => ({ ...p, [app.id]: v }))}
            isLast={idx === 3}
          />
        ))}
      </SettingsGroup>

      <SettingsGroup>
        {APP_LIST.slice(4).map((app, idx, arr) => (
          <SettingsRow
            key={app.id}
            icon={app.icon}
            iconBg={app.bg}
            title={app.name}
            switchValue={apps[app.id]}
            onSwitchChange={(v) => setApps((p) => ({ ...p, [app.id]: v }))}
            isLast={idx === arr.length - 1}
          />
        ))}
      </SettingsGroup>

      <TouchableOpacity
        activeOpacity={0.82}
        onPress={() => {
          Haptics.impactAsync(Haptics.ImpactFeedbackStyle.Light).catch(() => {});
          onSendTest();
        }}
        style={styles.whitePillBtn}
      >
        <Text style={styles.whitePillText}>Send Test Notification</Text>
      </TouchableOpacity>
    </SubScreenShell>
  );
}

// ── Focus (Scheduled DND + Sleep) ─────────────────────────────────────────────

export function FocusScreen({
  focusMode,
  onApplyDnd,
  onApplyFocus,
  onBack,
}: {
  focusMode: FocusModeState;
  onApplyDnd: (enabled: boolean) => void;
  onApplyFocus: (next: FocusModeState) => void;
  onBack: () => void;
}) {
  const [dnd, setDnd] = useState(true);
  const [fm, setFm] = useState<FocusModeState>(focusMode);

  useEffect(() => {
    setFm(focusMode);
  }, [focusMode]);

  const updateFocus = (patch: Partial<FocusModeState>) => {
    const next = { ...fm, ...patch };
    setFm(next);
    onApplyFocus(next);
  };

  return (
    <SubScreenShell title="Focus" onBack={onBack}>
      <SettingsGroup title="Do Not Disturb (0x0008)">
        <SettingsRow
          icon="notifications-off"
          iconBg="#A78BFA"
          title="Scheduled Do Not Disturb"
          subtitle="23:00 – 07:00 daily"
          switchValue={dnd}
          onSwitchChange={(v) => {
            setDnd(v);
            onApplyDnd(v);
          }}
          isLast
        />
      </SettingsGroup>

      <SettingsGroup
        title="Sleep Focus Mode (0x0025)"
        footer="Compiled into v1.0.6 (protocol_focus_mode.c)."
      >
        <SettingsRow
          icon="bed"
          iconBg="#8B5CF6"
          title="Sleep Focus"
          subtitle="Dim screen & silence alerts"
          switchValue={fm.sleepModeSwitch}
          onSwitchChange={(v) => updateFocus({ sleepModeSwitch: v })}
        />
        <SettingsRow
          icon="time-outline"
          iconBg="#6366F1"
          title="Scheduled Sleep Window"
          subtitle={`${String(fm.startHour).padStart(2, "0")}:${String(fm.startMinute).padStart(2, "0")} – ${String(fm.endHour).padStart(2, "0")}:${String(fm.endMinute).padStart(2, "0")}`}
          switchValue={fm.scheduleEnabled}
          onSwitchChange={(v) => updateFocus({ scheduleEnabled: v })}
          isLast
        />
      </SettingsGroup>
    </SubScreenShell>
  );
}

// ── Alarms (Empty State + List + Add) ─────────────────────────────────────────

interface AlarmItem {
  id: number;
  hour: number;
  minute: number;
  enabled: boolean;
}

export function AlarmsScreen({
  onSetAlarm,
  onBack,
}: {
  onSetAlarm: (opts: { alarmId: number; hour: number; minute: number; enabled: boolean }) => void;
  onBack: () => void;
}) {
  const [alarms, setAlarms] = useState<AlarmItem[]>([]);
  const pad = (n: number) => String(n).padStart(2, "0");

  const addAlarm = () => {
    const next: AlarmItem = { id: alarms.length + 1, hour: 7, minute: 30, enabled: true };
    setAlarms((p) => [...p, next]);
    onSetAlarm({ alarmId: next.id, hour: next.hour, minute: next.minute, enabled: true });
  };

  return (
    <SubScreenShell title="Alarms" onBack={onBack}>
      {alarms.length === 0 ? (
        <View style={styles.emptyWrap}>
          <View style={styles.emptyIconCircle}>
            <Ionicons name="alarm" size={64} color="#5B6170" />
          </View>
          <Text style={styles.emptyHeading}>Alarm not set</Text>
          <TouchableOpacity
            activeOpacity={0.85}
            onPress={() => {
              Haptics.impactAsync(Haptics.ImpactFeedbackStyle.Light).catch(() => {});
              addAlarm();
            }}
            style={[styles.whitePillBtn, { width: "100%", marginTop: 48 }]}
          >
            <Text style={styles.whitePillText}>Add an Alarm</Text>
          </TouchableOpacity>
        </View>
      ) : (
        <>
          <SettingsGroup>
            {alarms.map((a, idx) => (
              <SettingsRow
                key={a.id}
                title={`${pad(a.hour)}:${pad(a.minute)}`}
                subtitle="Mon–Fri · Vibrate"
                switchValue={a.enabled}
                onSwitchChange={(v) => {
                  setAlarms((p) => p.map((x) => (x.id === a.id ? { ...x, enabled: v } : x)));
                  onSetAlarm({ alarmId: a.id, hour: a.hour, minute: a.minute, enabled: v });
                }}
                isLast={idx === alarms.length - 1}
              />
            ))}
          </SettingsGroup>
          <TouchableOpacity
            activeOpacity={0.85}
            onPress={addAlarm}
            style={styles.whitePillBtn}
          >
            <Text style={styles.whitePillText}>Add an Alarm</Text>
          </TouchableOpacity>
        </>
      )}
    </SubScreenShell>
  );
}

// ── Weather ───────────────────────────────────────────────────────────────────

export function WeatherScreen({
  lastSynced,
  onSyncWeather,
  onBack,
}: {
  lastSynced: string;
  onSyncWeather: (city: string) => void;
  onBack: () => void;
}) {
  const [city, setCity] = useState("Local");

  return (
    <SubScreenShell title="Weather" onBack={onBack}>
      <Text style={styles.helperText}>
        Each update can sync the next 6 hours of weather to the watch.
      </Text>
      <SettingsGroup>
        <SettingsRow
          title="Sync Weather to Watch"
          subtitle={lastSynced}
          onPress={() => onSyncWeather(city)}
          isLast
          rightElement={<Ionicons name="refresh" size={20} color={COLORS.inkSecondary} />}
        />
      </SettingsGroup>

      <SettingsGroup title="Locations">
        <SettingsRow
          icon="location"
          iconBg={COLORS.grayIcon}
          title={city || "Unknown"}
          subtitle="22°C · Sunny · Authorized"
          isLast
        />
      </SettingsGroup>

      <View style={styles.inputRow}>
        <TextInput
          value={city}
          onChangeText={setCity}
          placeholder="City name"
          placeholderTextColor={COLORS.inkMuted}
          style={styles.cityInput}
        />
      </View>

      <TouchableOpacity
        activeOpacity={0.85}
        onPress={() => {
          Haptics.selectionAsync().catch(() => {});
          onSyncWeather(city || "Local");
        }}
        style={styles.whitePillBtn}
      >
        <Text style={styles.whitePillText}>Sync City Weather</Text>
      </TouchableOpacity>
    </SubScreenShell>
  );
}

// ── Face Gallery (Installed + Online Store) ───────────────────────────────────

const STORE_FILTERS: Array<{
  key: "all" | 1 | 2 | 6;
  label: string;
  icon: keyof typeof Ionicons.glyphMap;
}> = [
  { key: "all", label: "All", icon: "apps-outline" },
  { key: 1, label: "Classic", icon: "watch-outline" },
  { key: 6, label: "Dynamic", icon: "sparkles-outline" },
  { key: 2, label: "Analog", icon: "time-outline" },
];

export function FacesGalleryScreen({
  dials,
  activeDial,
  totalBytes,
  freeBytes,
  cloudSession,
  onlineDials,
  githubDials,
  githubLoading,
  githubError,
  installProgress,
  onCloudLogin,
  onCloudLogout,
  onRefreshOnlineDials,
  onRefreshGitHubDials,
  onInstallOnlineDial,
  onSelectDial,
  onDeleteDial,
  onBack,
}: {
  dials: WatchDialInfo[];
  activeDial: string;
  totalBytes: number;
  freeBytes: number;
  cloudSession: CloudSession | null;
  onlineDials: OnlineDial[];
  githubDials: OnlineDial[];
  githubLoading: boolean;
  githubError: string;
  installProgress: { dialName: string; stage: string; pct: number } | null;
  onCloudLogin: (
    email: string,
    password: string,
    remember?: boolean
  ) => Promise<{ ok: boolean; message: string }>;
  onCloudLogout: () => void;
  onRefreshOnlineDials: () => Promise<void>;
  onRefreshGitHubDials: () => Promise<void>;
  onInstallOnlineDial: (dial: OnlineDial) => Promise<void>;
  onSelectDial: (name: string) => void;
  onDeleteDial: (name: string) => void;
  onBack: () => void;
}) {
  const [tab, setTab] = useState<"installed" | "github" | "store">("installed");
  const [editing, setEditing] = useState(false);
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [remember, setRemember] = useState(true);
  const [authBusy, setAuthBusy] = useState(false);
  const [authError, setAuthError] = useState("");
  const [refreshingStore, setRefreshingStore] = useState(false);
  const [storeFilter, setStoreFilter] = useState<"all" | 1 | 2 | 6>("all");
  const [githubCategory, setGithubCategory] = useState<"all" | "custom" | "stock">("all");
  const [search, setSearch] = useState("");

  useEffect(() => {
    if (githubDials.length === 0 && !githubLoading && !githubError) {
      onRefreshGitHubDials().catch(() => {});
    }
  }, []);

  const usedPct = Math.max(
    4,
    Math.min(100, Math.round(((totalBytes - freeBytes) / Math.max(1, totalBytes)) * 100))
  );

  const installedNames = new Set(dials.map((d) => d.name.toLowerCase()));

  const filterCatalog = (list: OnlineDial[], catFilter?: "all" | "custom" | "stock") =>
    list.filter((d) => {
      if (catFilter && catFilter !== "all" && (d.category ?? "stock") !== catFilter) return false;
      if (storeFilter !== "all" && d.type !== storeFilter) return false;
      if (search.trim()) {
        const q = search.trim().toLowerCase();
        return d.name.toLowerCase().includes(q) || d.fileName.toLowerCase().includes(q);
      }
      return true;
    });

  const customCount = githubDials.filter((d) => d.category === "custom").length;
  const stockCount = githubDials.length - customCount;
  const filteredOnline = filterCatalog(onlineDials);
  const filteredGitHub = filterCatalog(githubDials, githubCategory);

  const confirmDelete = (name: string, label?: string) => {
    Alert.alert("Delete Watch Face", `Remove ${label ?? name} from watch storage?`, [
      { text: "Cancel", style: "cancel" },
      { text: "Delete", style: "destructive", onPress: () => onDeleteDial(name) },
    ]);
  };

  const confirmInstall = (dial: OnlineDial) => {
    if (installProgress) return;
    const freeKb = Math.round(freeBytes / 1024);
    Alert.alert(
      `Install "${dial.name}"`,
      `Package size: ~${Math.round(dial.packageSizeKb)} KB\nFree watch storage: ${freeKb} KB\n\nDownload, compile, and upload over BLE to /creek/dial.bin?`,
      [
        { text: "Cancel", style: "cancel" },
        {
          text: "Install",
          onPress: () => {
            Haptics.selectionAsync().catch(() => {});
            onInstallOnlineDial(dial);
          },
        },
      ]
    );
  };

  const handleLogin = async () => {
    setAuthBusy(true);
    setAuthError("");
    const res = await onCloudLogin(email, password, remember);
    setAuthBusy(false);
    if (!res.ok) {
      setAuthError(res.message);
    } else {
      setPassword("");
    }
  };

  const handleRefreshStore = async () => {
    setRefreshingStore(true);
    try {
      await onRefreshOnlineDials();
    } finally {
      setRefreshingStore(false);
    }
  };

  return (
    <SubScreenShell
      title="Face Gallery"
      onBack={onBack}
      right={
        tab === "installed" ? (
          <TouchableOpacity onPress={() => setEditing((v) => !v)}>
            <Text style={{ color: COLORS.blue, fontSize: 14, fontWeight: "600" }}>
              {editing ? "Done" : "Edit"}
            </Text>
          </TouchableOpacity>
        ) : tab === "store" && cloudSession ? (
          <TouchableOpacity onPress={onCloudLogout}>
            <Text style={{ color: COLORS.inkSecondary, fontSize: 13, fontWeight: "600" }}>
              Sign out
            </Text>
          </TouchableOpacity>
        ) : undefined
      }
    >
      {/* Segmented Tabs */}
      <View style={styles.segmentWrap}>
        <TouchableOpacity
          activeOpacity={0.85}
          onPress={() => setTab("installed")}
          style={[styles.segmentBtn, tab === "installed" && styles.segmentBtnActive]}
        >
          <Ionicons
            name="watch-outline"
            size={15}
            color={tab === "installed" ? COLORS.ink : COLORS.inkSecondary}
          />
          <Text style={[styles.segmentText, tab === "installed" && styles.segmentTextActive]}>
            Installed ({dials.length})
          </Text>
        </TouchableOpacity>
        <TouchableOpacity
          activeOpacity={0.85}
          onPress={() => setTab("github")}
          style={[styles.segmentBtn, tab === "github" && styles.segmentBtnActive]}
        >
          <Ionicons
            name="logo-github"
            size={15}
            color={tab === "github" ? COLORS.ink : COLORS.inkSecondary}
          />
          <Text style={[styles.segmentText, tab === "github" && styles.segmentTextActive]}>
            GitHub
          </Text>
        </TouchableOpacity>
        <TouchableOpacity
          activeOpacity={0.85}
          onPress={() => setTab("store")}
          style={[styles.segmentBtn, tab === "store" && styles.segmentBtnActive]}
        >
          <Ionicons
            name="cloud-outline"
            size={15}
            color={tab === "store" ? COLORS.ink : COLORS.inkSecondary}
          />
          <Text style={[styles.segmentText, tab === "store" && styles.segmentTextActive]}>
            Cloud
          </Text>
        </TouchableOpacity>
      </View>

      {/* Active Install Progress Banner */}
      {installProgress ? (
        <View style={styles.progressCard}>
          <View style={{ flexDirection: "row", justifyContent: "space-between", marginBottom: 6 }}>
            <Text style={{ color: COLORS.ink, fontSize: 13, fontWeight: "600" }} numberOfLines={1}>
              {installProgress.dialName}
            </Text>
            <Text style={{ color: COLORS.blue, fontSize: 12, fontWeight: "600" }}>
              {installProgress.pct}%
            </Text>
          </View>
          <Text style={{ color: COLORS.inkSecondary, fontSize: 12, marginBottom: 8 }}>
            {installProgress.stage}
          </Text>
          <View style={styles.storageTrack}>
            <View
              style={[
                styles.storageFill,
                { width: `${Math.max(3, Math.min(100, installProgress.pct))}%`, backgroundColor: COLORS.blue },
              ]}
            />
          </View>
        </View>
      ) : null}

      {tab === "installed" ? (
        <>
          <View style={styles.storageCard}>
            <View style={{ flexDirection: "row", justifyContent: "space-between", marginBottom: 8 }}>
              <Text style={{ color: COLORS.ink, fontSize: 13, fontWeight: "600" }}>
                NOR Flash Storage
              </Text>
              <Text style={{ color: COLORS.inkSecondary, fontSize: 12 }}>
                {(freeBytes / 1048576).toFixed(2)} MB free / {(totalBytes / 1048576).toFixed(2)} MB
              </Text>
            </View>
            <View style={styles.storageTrack}>
              <View style={[styles.storageFill, { width: `${usedPct}%` }]} />
            </View>
          </View>

          <Text style={styles.sectionHeading}>Photo Watch Face</Text>
          <View style={styles.photoRow}>
            <View style={styles.addPhotoCircle}>
              <Ionicons name="camera-outline" size={32} color={COLORS.ink} />
              <Text style={styles.addPhotoText}>Add Photos</Text>
            </View>
            <Text style={styles.photoDesc}>
              Your watch supports {WATCH_DEFAULTS.name === "Btalk 3 GPS" ? 2 : 3} custom photo slots directly in hardware (`platePhotoPicSupportNum = 2`).
            </Text>
          </View>

          <Text style={styles.sectionHeading}>Installed Faces ({dials.length}/12)</Text>
          <View style={styles.faceGrid}>
            {dials.map((d) => {
              const meta = DIAL_PALETTES[d.name];
              const catalogMeta = resolveDialCatalogMeta(d.name, githubDials, onlineDials);
              const displayLabel =
                catalogMeta?.label ?? meta?.label ?? d.name.replace(/\.bin$/i, "");
              const isActive = d.name === activeDial;
              return (
                <View key={d.name} style={styles.faceGridItem}>
                  <WatchFaceThumb
                    name={d.name}
                    previewUrl={catalogMeta?.previewUrl}
                    size={98}
                    active={isActive}
                    onPress={() =>
                      editing && !isActive
                        ? confirmDelete(d.name, displayLabel)
                        : onSelectDial(d.name)
                    }
                  />
                  {editing && !isActive ? (
                    <TouchableOpacity
                      onPress={() => confirmDelete(d.name, displayLabel)}
                      style={styles.deleteBadge}
                    >
                      <Ionicons name="close" size={13} color="#FFFFFF" />
                    </TouchableOpacity>
                  ) : null}
                  <Text style={styles.faceGridLabel} numberOfLines={1}>
                    {displayLabel}
                  </Text>
                </View>
              );
            })}
          </View>
        </>
      ) : tab === "github" ? (
        <>
          <View style={styles.storeHeaderRow}>
            <Ionicons name="logo-github" size={20} color={COLORS.ink} />
            <View style={{ flex: 1 }}>
              <Text style={{ color: COLORS.ink, fontSize: 13, fontWeight: "600" }} numberOfLines={1}>
                {DEFAULT_GITHUB_DIAL_REPO}
              </Text>
              <Text style={{ color: COLORS.inkSecondary, fontSize: 11 }}>
                {filteredGitHub.length} faces · no sign-in · {(freeBytes / 1024).toFixed(0)} KB free
              </Text>
            </View>
            <TouchableOpacity
              activeOpacity={0.8}
              onPress={onRefreshGitHubDials}
              style={styles.miniBtn}
            >
              {githubLoading ? (
                <ActivityIndicator size="small" color={COLORS.ink} />
              ) : (
                <Ionicons name="refresh" size={16} color={COLORS.ink} />
              )}
            </TouchableOpacity>
          </View>

          {githubError ? (
            <View style={styles.authCard}>
              <Text style={styles.authError}>{githubError}</Text>
              <TouchableOpacity
                activeOpacity={0.85}
                onPress={onRefreshGitHubDials}
                style={styles.whitePillBtnRow}
              >
                <Ionicons name="refresh" size={17} color="#090A0C" />
                <Text style={styles.whitePillText}>Retry</Text>
              </TouchableOpacity>
            </View>
          ) : githubLoading && githubDials.length === 0 ? (
            <View style={{ alignItems: "center", paddingVertical: 48, gap: 10 }}>
              <ActivityIndicator size="large" color={COLORS.ink} />
              <Text style={{ color: COLORS.inkSecondary, fontSize: 13 }}>
                Loading faces from GitHub…
              </Text>
            </View>
          ) : (
            <>
              <View style={styles.searchWrap}>
                <Ionicons name="search-outline" size={16} color={COLORS.inkMuted} />
                <TextInput
                  value={search}
                  onChangeText={setSearch}
                  placeholder="Search GitHub faces…"
                  placeholderTextColor={COLORS.inkMuted}
                  style={styles.searchFlexInput}
                />
                {search.length > 0 ? (
                  <TouchableOpacity onPress={() => setSearch("")} hitSlop={8}>
                    <Ionicons name="close-circle" size={17} color={COLORS.inkMuted} />
                  </TouchableOpacity>
                ) : null}
              </View>

              <View style={styles.catFilterRow}>
                {(
                  [
                    { key: "all", label: `All (${githubDials.length})`, icon: "layers-outline" },
                    { key: "custom", label: `Created (${customCount})`, icon: "color-wand-outline" },
                    { key: "stock", label: `Stock (${stockCount})`, icon: "albums-outline" },
                  ] as const
                ).map((c) => {
                  const active = githubCategory === c.key;
                  return (
                    <TouchableOpacity
                      key={c.key}
                      activeOpacity={0.8}
                      onPress={() => setGithubCategory(c.key)}
                      style={[styles.catPill, active && styles.catPillActive]}
                    >
                      <Ionicons
                        name={c.icon}
                        size={13}
                        color={active ? COLORS.ink : COLORS.inkSecondary}
                      />
                      <Text style={[styles.catText, active && styles.catTextActive]}>
                        {c.label}
                      </Text>
                    </TouchableOpacity>
                  );
                })}
              </View>

              <View style={styles.filterRow}>
                {STORE_FILTERS.map((f) => {
                  const active = storeFilter === f.key;
                  return (
                    <TouchableOpacity
                      key={String(f.key)}
                      activeOpacity={0.8}
                      onPress={() => setStoreFilter(f.key)}
                      style={[styles.filterPill, active && styles.filterPillActive]}
                    >
                      <Ionicons
                        name={f.icon}
                        size={13}
                        color={active ? "#090A0C" : COLORS.inkSecondary}
                      />
                      <Text style={[styles.filterText, active && styles.filterTextActive]}>
                        {f.label}
                      </Text>
                    </TouchableOpacity>
                  );
                })}
              </View>

              <View style={styles.faceGrid}>
                {filteredGitHub.map((d) => {
                  const isInstalled =
                    installedNames.has(`${d.fileName}.bin`.toLowerCase()) ||
                    installedNames.has(d.fileName.toLowerCase());
                  const isCustom = d.category === "custom";
                  return (
                    <TouchableOpacity
                      key={d.id}
                      activeOpacity={0.8}
                      disabled={Boolean(installProgress)}
                      onPress={() => confirmInstall(d)}
                      style={[styles.faceGridItem, installProgress && { opacity: 0.55 }]}
                    >
                      <View
                        style={[
                          styles.onlineThumbWrap,
                          isCustom && styles.onlineThumbCustom,
                          isInstalled && styles.onlineThumbInstalled,
                        ]}
                      >
                        <Image source={{ uri: d.previewUrl }} style={styles.onlineThumbImg} />
                        {isCustom ? (
                          <View style={styles.customBadge}>
                            <Text style={styles.customBadgeText}>CUSTOM</Text>
                          </View>
                        ) : null}
                        {isInstalled ? (
                          <View style={styles.installedBadge}>
                            <Ionicons name="checkmark" size={11} color="#090A0C" />
                          </View>
                        ) : null}
                      </View>
                      <Text style={styles.faceGridLabel} numberOfLines={1}>
                        {d.name}
                      </Text>
                      <Text style={styles.onlineSizeLabel}>
                        {Math.round(d.packageSizeKb)} KB
                      </Text>
                    </TouchableOpacity>
                  );
                })}
              </View>
            </>
          )}
        </>
      ) : !cloudSession ? (
        <View style={styles.authCard}>
          <View style={styles.authIconCircle}>
            <Ionicons name="cloud-download-outline" size={26} color={COLORS.ink} />
          </View>
          <Text style={styles.authTitle}>Sign in to FitBeing Cloud</Text>
          <Text style={styles.authSubtitle}>
            Browse official watch faces for Btalk 3 GPS. Credentials can be stored encrypted in Android Keystore.
          </Text>

          <View style={styles.iconInputRow}>
            <Ionicons name="mail-outline" size={17} color={COLORS.inkMuted} />
            <TextInput
              value={email}
              onChangeText={setEmail}
              placeholder="Email address"
              placeholderTextColor={COLORS.inkMuted}
              autoCapitalize="none"
              keyboardType="email-address"
              style={styles.iconTextInput}
            />
          </View>
          <View style={styles.iconInputRow}>
            <Ionicons name="lock-closed-outline" size={17} color={COLORS.inkMuted} />
            <TextInput
              value={password}
              onChangeText={setPassword}
              placeholder="Password"
              placeholderTextColor={COLORS.inkMuted}
              secureTextEntry
              style={styles.iconTextInput}
            />
          </View>

          <TouchableOpacity
            activeOpacity={0.8}
            onPress={() => setRemember((v) => !v)}
            style={styles.rememberToggleRow}
          >
            <Ionicons
              name={remember ? "checkbox" : "square-outline"}
              size={18}
              color={remember ? COLORS.green : COLORS.inkMuted}
            />
            <Text style={styles.rememberToggleText}>Remember credentials</Text>
          </TouchableOpacity>

          {authError ? <Text style={styles.authError}>{authError}</Text> : null}

          <TouchableOpacity
            activeOpacity={0.85}
            disabled={authBusy}
            onPress={handleLogin}
            style={[styles.whitePillBtnRow, authBusy && { opacity: 0.6 }]}
          >
            {authBusy ? (
              <ActivityIndicator color="#090A0C" />
            ) : (
              <>
                <Ionicons name="log-in-outline" size={18} color="#090A0C" />
                <Text style={styles.whitePillText}>Sign In &amp; Load Catalog</Text>
              </>
            )}
          </TouchableOpacity>
        </View>
      ) : (
        <>
          <View style={styles.storeHeaderRow}>
            <View style={{ flex: 1 }}>
              <Text style={{ color: COLORS.ink, fontSize: 13, fontWeight: "600" }} numberOfLines={1}>
                {cloudSession.email}
              </Text>
              <Text style={{ color: COLORS.inkSecondary, fontSize: 11 }}>
                {filteredOnline.length} faces available · {(freeBytes / 1024).toFixed(0)} KB free
              </Text>
            </View>
            <TouchableOpacity
              activeOpacity={0.8}
              onPress={handleRefreshStore}
              style={styles.miniBtn}
            >
              {refreshingStore ? (
                <ActivityIndicator size="small" color={COLORS.ink} />
              ) : (
                <Ionicons name="refresh" size={16} color={COLORS.ink} />
              )}
            </TouchableOpacity>
          </View>

          <View style={styles.searchWrap}>
            <Ionicons name="search-outline" size={16} color={COLORS.inkMuted} />
            <TextInput
              value={search}
              onChangeText={setSearch}
              placeholder="Search watch faces…"
              placeholderTextColor={COLORS.inkMuted}
              style={styles.searchFlexInput}
            />
            {search.length > 0 ? (
              <TouchableOpacity onPress={() => setSearch("")} hitSlop={8}>
                <Ionicons name="close-circle" size={17} color={COLORS.inkMuted} />
              </TouchableOpacity>
            ) : null}
          </View>

          <View style={styles.filterRow}>
            {STORE_FILTERS.map((f) => {
              const active = storeFilter === f.key;
              return (
                <TouchableOpacity
                  key={String(f.key)}
                  activeOpacity={0.8}
                  onPress={() => setStoreFilter(f.key)}
                  style={[styles.filterPill, active && styles.filterPillActive]}
                >
                  <Ionicons
                    name={f.icon}
                    size={13}
                    color={active ? "#090A0C" : COLORS.inkSecondary}
                  />
                  <Text style={[styles.filterText, active && styles.filterTextActive]}>
                    {f.label}
                  </Text>
                </TouchableOpacity>
              );
            })}
          </View>

          <View style={styles.faceGrid}>
            {filteredOnline.map((d) => {
              const isInstalled =
                installedNames.has(`${d.fileName}.bin`.toLowerCase()) ||
                installedNames.has(d.fileName.toLowerCase());
              return (
                <TouchableOpacity
                  key={d.id}
                  activeOpacity={0.8}
                  disabled={Boolean(installProgress)}
                  onPress={() => confirmInstall(d)}
                  style={[styles.faceGridItem, installProgress && { opacity: 0.55 }]}
                >
                  <View style={[styles.onlineThumbWrap, isInstalled && styles.onlineThumbInstalled]}>
                    <Image source={{ uri: d.previewUrl }} style={styles.onlineThumbImg} />
                    {isInstalled ? (
                      <View style={styles.installedBadge}>
                        <Ionicons name="checkmark" size={11} color="#090A0C" />
                      </View>
                    ) : null}
                  </View>
                  <Text style={styles.faceGridLabel} numberOfLines={1}>
                    {d.name}
                  </Text>
                  <Text style={styles.onlineSizeLabel}>
                    {Math.round(d.packageSizeKb)} KB
                  </Text>
                </TouchableOpacity>
              );
            })}
          </View>
        </>
      )}
    </SubScreenShell>
  );
}

// ── General / About / Developer Lab ──────────────────────────────────────────

export function GeneralScreen({
  watchName,
  firmwareVersion,
  cloudSession,
  watchBattery,
  isConnected,
  simMode,
  onOpenSignIn,
  onCheckFirmware,
  onInstallFirmware,
  onRenameWatch,
  onSyncTime,
  onOpenDiagnostics,
  onOpenLab,
  onSystemAction,
  onBack,
}: {
  watchName: string;
  firmwareVersion: string;
  cloudSession: CloudSession | null;
  watchBattery: number;
  isConnected: boolean;
  simMode: boolean;
  onOpenSignIn: () => void;
  onCheckFirmware: (recoverFlag?: number) => Promise<FirmwareUpdateInfo | null>;
  onInstallFirmware: (
    info: FirmwareUpdateInfo,
    onProgress: (pct: number, stage: string) => void
  ) => Promise<void>;
  onRenameWatch: (name: string) => void;
  onSyncTime: () => void;
  onOpenDiagnostics: () => void;
  onOpenLab: () => void;
  onSystemAction: (action: SystemAction) => void;
  onBack: () => void;
}) {
  const [name, setName] = useState(watchName);
  const [fwChecking, setFwChecking] = useState(false);
  const [fwChecked, setFwChecked] = useState(false);
  const [fwError, setFwError] = useState("");
  const [fwInfo, setFwInfo] = useState<FirmwareUpdateInfo | null>(null);
  const [fwProgress, setFwProgress] = useState<{ pct: number; stage: string } | null>(null);

  const handleCheckFw = async () => {
    if (!cloudSession) {
      Alert.alert(
        "Sign in required",
        "Sign in to your FitBeing account to check Creek's cloud server for firmware updates.",
        [
          { text: "Cancel", style: "cancel" },
          { text: "Sign In", onPress: onOpenSignIn },
        ]
      );
      return;
    }
    setFwChecking(true);
    setFwError("");
    try {
      const result = await onCheckFirmware(0);
      setFwInfo(result);
      setFwChecked(true);
    } catch (err) {
      setFwError(err instanceof Error ? err.message : String(err));
    } finally {
      setFwChecking(false);
    }
  };

  const handleStartOta = (info: FirmwareUpdateInfo) => {
    if (!simMode && !isConnected) {
      Alert.alert("Watch disconnected", "Connect to your watch via Bluetooth before installing firmware.");
      return;
    }
    if (!simMode && watchBattery < info.minWatchBattery) {
      Alert.alert(
        "Battery too low",
        `Watch battery is ${watchBattery}%. Please charge it to at least ${info.minWatchBattery}% before flashing v${info.version}.`
      );
      return;
    }
    Alert.alert(
      `Install Firmware v${info.version}?`,
      `This will download ${info.otaFileName}, verify hardware ID 4058 (0x0fda), and flash your watch over BLE.\n\nKeep Bluetooth on and keep the watch close until it finishes rebooting.`,
      [
        { text: "Cancel", style: "cancel" },
        {
          text: "Download & Install",
          onPress: async () => {
            setFwError("");
            setFwProgress({ pct: 1, stage: "Downloading firmware…" });
            try {
              await onInstallFirmware(info, (pct, stage) => setFwProgress({ pct, stage }));
              Haptics.notificationAsync(Haptics.NotificationFeedbackType.Success).catch(() => {});
              Alert.alert(
                "Firmware Sent",
                `v${info.version} has been transferred and verified. Your watch should reboot to complete the update.`
              );
            } catch (err) {
              setFwError(err instanceof Error ? err.message : String(err));
              Alert.alert("Update Failed", err instanceof Error ? err.message : String(err));
            } finally {
              setFwProgress(null);
            }
          },
        },
      ]
    );
  };

  const confirmSys = (action: SystemAction, label: string, destructive = false) => {
    Alert.alert(label, `Send remote command '${action}' (0x0006) to your watch?`, [
      { text: "Cancel", style: "cancel" },
      {
        text: "Proceed",
        style: destructive ? "destructive" : "default",
        onPress: () => onSystemAction(action),
      },
    ]);
  };

  return (
    <SubScreenShell title="General" onBack={onBack}>
      <View style={styles.nameCard}>
        <TextInput
          value={name}
          onChangeText={setName}
          onEndEditing={() => name.trim() && onRenameWatch(name.trim())}
          style={styles.nameInput}
          placeholder="Watch name"
          placeholderTextColor={COLORS.inkMuted}
        />
        <Ionicons name="pencil" size={18} color={COLORS.inkSecondary} />
      </View>

      <SettingsGroup>
        <SettingsRow title="Model No." rightText={String(WATCH_DEFAULTS.deviceId)} />
        <SettingsRow title="Bluetooth" rightText={WATCH_DEFAULTS.mac} />
        <SettingsRow title="Serial Number" rightText={WATCH_DEFAULTS.serial} />
        <SettingsRow title="Version" rightText={`Kriki OS V${firmwareVersion}`} isLast />
      </SettingsGroup>

      <SettingsGroup
        title="Firmware Update (OTA)"
        footer={
          fwError
            ? `Error: ${fwError}`
            : fwInfo
            ? `${fwInfo.otaFileName} · min ${fwInfo.minWatchBattery}% battery · otaFrame v${fwInfo.otaFrameVersion}`
            : "Checks Creek cloud (appFrameVersion=3, hardware ID 4058) and verifies 0x0fda before flashing."
        }
      >
        <SettingsRow
          icon="cloud-download-outline"
          iconBg={fwInfo ? COLORS.green : COLORS.blue}
          title={fwChecking ? "Checking for updates…" : "Check for Firmware Update"}
          subtitle={
            fwInfo
              ? `Update available: v${fwInfo.version}`
              : fwChecked
              ? `Up to date (Kriki OS V${firmwareVersion})`
              : cloudSession
              ? `Current: Kriki OS V${firmwareVersion}`
              : "Sign in to check Creek cloud"
          }
          rightText={fwChecking ? "" : fwInfo ? `v${fwInfo.version}` : ""}
          showChevron={!fwChecking}
          isLast={!fwInfo && !fwProgress}
          onPress={() => {
            if (!fwChecking && !fwProgress) void handleCheckFw();
          }}
        />
        {fwInfo ? (
          <View style={styles.otaCard}>
            <Text style={styles.otaTitle}>v{fwInfo.version} available</Text>
            {fwInfo.releaseNotes ? (
              <Text style={styles.otaNotes}>{fwInfo.releaseNotes}</Text>
            ) : null}
            <Text style={styles.otaMeta}>
              Package: {fwInfo.otaFileName} · Watch battery: {watchBattery}%
            </Text>
            {fwProgress ? (
              <View style={styles.otaProgressWrap}>
                <View style={styles.otaProgressTrack}>
                  <View style={[styles.otaProgressFill, { width: `${fwProgress.pct}%` }]} />
                </View>
                <Text style={styles.otaProgressText}>
                  {fwProgress.stage} ({fwProgress.pct}%)
                </Text>
              </View>
            ) : (
              <TouchableOpacity
                activeOpacity={0.85}
                onPress={() => handleStartOta(fwInfo)}
                style={styles.otaBtn}
              >
                <Ionicons name="download-outline" size={16} color="#090A0C" />
                <Text style={styles.otaBtnText}>Download & Install v{fwInfo.version}</Text>
              </TouchableOpacity>
            )}
          </View>
        ) : null}
      </SettingsGroup>

      <SettingsGroup title="System & Engineering">
        <SettingsRow
          icon="time-outline"
          iconBg={COLORS.blue}
          title="Sync Date & Time"
          subtitle="Command 0x0002"
          showChevron
          onPress={onSyncTime}
        />
        <SettingsRow
          icon="hardware-chip-outline"
          iconBg={COLORS.cyan}
          title="Hardware & Diagnostics"
          subtitle="Sensors, voltage, logs (0x0001 / 0x0020 / 0x0021)"
          showChevron
          onPress={onOpenDiagnostics}
        />
        <SettingsRow
          icon="terminal-outline"
          iconBg={COLORS.grayIcon}
          title="Developer BLE Lab"
          subtitle="Raw Creek frames & CRC-16 log"
          showChevron
          isLast
          onPress={onOpenLab}
        />
      </SettingsGroup>

      <SettingsGroup title="Remote System Control (0x0006)">
        <SettingsRow
          icon="refresh-outline"
          iconBg={COLORS.amber}
          title="Restart Watch"
          showChevron
          onPress={() => confirmSys("restart", "Restart Watch")}
        />
        <SettingsRow
          icon="airplane-outline"
          iconBg={COLORS.blue}
          title="Airplane Mode"
          showChevron
          onPress={() => confirmSys("airplaneMode", "Airplane Mode")}
        />
        <SettingsRow
          icon="bluetooth-outline"
          iconBg={COLORS.grayIcon}
          title="Clear Bluetooth Bond Info"
          showChevron
          onPress={() => confirmSys("btInfoClean", "Clear BT Info", true)}
        />
        <SettingsRow
          icon="power-outline"
          iconBg={COLORS.orange}
          title="Power Off Watch"
          showChevron
          onPress={() => confirmSys("powerOff", "Power Off Watch", true)}
        />
        <SettingsRow
          icon="trash-outline"
          iconBg={COLORS.red}
          title="Factory Reset"
          showChevron
          isLast
          onPress={() => confirmSys("factoryReset", "Factory Reset Watch", true)}
        />
      </SettingsGroup>
    </SubScreenShell>
  );
}

// ── Watch App Menu Reorder / Hide (0x0026) ────────────────────────────────────

export function AppMenuScreen({
  appList,
  status,
  onRefresh,
  onSave,
  onBack,
}: {
  appList: WatchAppListReply;
  status?: string;
  onRefresh: () => void;
  onSave: (ids: number[]) => void;
  onBack: () => void;
}) {
  const [order, setOrder] = useState<number[]>(appList.appIds);
  useEffect(() => {
    setOrder(appList.appIds);
  }, [appList]);
  const allCandidates = [0, 1, 3, 4, 6, 7, 13, 17, 18, 19, 20, 21, 22, 24, 25, 26, 27, 28, 29, 30];

  const move = (idx: number, delta: number) => {
    const next = [...order];
    const target = idx + delta;
    if (target < 0 || target >= next.length) return;
    [next[idx], next[target]] = [next[target], next[idx]];
    setOrder(next);
  };

  const toggle = (id: number) => {
    setOrder((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  const hidden = allCandidates.filter((id) => !order.includes(id));

  return (
    <SubScreenShell
      title="Watch App Menu"
      onBack={onBack}
      right={
        <TouchableOpacity onPress={onRefresh}>
          <Ionicons name="refresh" size={20} color={COLORS.ink} />
        </TouchableOpacity>
      }
    >
      {status ? <Text style={styles.helperText}>{status}</Text> : null}
      <SettingsGroup
        title={`Watch App Menu (0x0026)`}
        footer="Live-tested on Btalk 3 GPS (Kriki OS V1.0.4): firmware returns rsv[2]=1 (unsupported) for both INQUIRE and SET."
      >
        <SettingsRow
          icon="alert-circle-outline"
          iconBg={COLORS.amber}
          title="Firmware Status"
          rightText="Unsupported (0x0026)"
          isLast
        />
      </SettingsGroup>
      <SettingsGroup
        title={`Visible on Watch (${order.length}/${appList.maxShow})`}
        footer="Reorder or hide items in the watch launcher menu via Creek 0x0026."
      >
        {order.map((id, idx) => (
          <SettingsRow
            key={id}
            title={APP_LIST_NAMES[id] ?? `App #${id}`}
            subtitle={`ID ${id}`}
            isLast={idx === order.length - 1}
            rightElement={
              <View style={{ flexDirection: "row", alignItems: "center", gap: 6 }}>
                <TouchableOpacity onPress={() => move(idx, -1)} style={styles.miniBtn}>
                  <Ionicons name="arrow-up" size={14} color={COLORS.ink} />
                </TouchableOpacity>
                <TouchableOpacity onPress={() => move(idx, 1)} style={styles.miniBtn}>
                  <Ionicons name="arrow-down" size={14} color={COLORS.ink} />
                </TouchableOpacity>
                <TouchableOpacity onPress={() => toggle(id)} style={styles.miniBtn}>
                  <Ionicons name="eye-off-outline" size={14} color={COLORS.red} />
                </TouchableOpacity>
              </View>
            }
          />
        ))}
      </SettingsGroup>

      {hidden.length > 0 ? (
        <SettingsGroup title="Hidden / Available">
          {hidden.map((id, idx) => (
            <SettingsRow
              key={id}
              title={APP_LIST_NAMES[id] ?? `App #${id}`}
              subtitle={`ID ${id}`}
              isLast={idx === hidden.length - 1}
              rightElement={
                <TouchableOpacity onPress={() => toggle(id)} style={styles.miniBtn}>
                  <Ionicons name="add" size={16} color={COLORS.green} />
                </TouchableOpacity>
              }
            />
          ))}
        </SettingsGroup>
      ) : null}

      <TouchableOpacity
        activeOpacity={0.85}
        onPress={() => onSave(order)}
        style={styles.whitePillBtn}
      >
        <Text style={styles.whitePillText}>Save Menu to Watch (0x0026)</Text>
      </TouchableOpacity>
    </SubScreenShell>
  );
}

// ── Hardware Telemetry, Sensor Algos & Firmware Logs ──────────────────────────

export function DiagnosticsScreen({
  deviceInfo,
  sensorVersions,
  onRefresh,
  onPullLog,
  onBack,
}: {
  deviceInfo: DeviceInfo;
  sensorVersions: SensorAlgoVersions;
  onRefresh: () => void;
  onPullLog: (logType: LogTranType) => void;
  onBack: () => void;
}) {
  const hwEntries = Object.entries(deviceInfo.hardware);
  return (
    <SubScreenShell
      title="Hardware & Sensors"
      onBack={onBack}
      right={
        <TouchableOpacity onPress={onRefresh}>
          <Ionicons name="refresh" size={20} color={COLORS.ink} />
        </TouchableOpacity>
      }
    >
      <SettingsGroup title="Hidden Device Telemetry (0x0001)">
        <SettingsRow title="Battery Voltage" rightText={`${deviceInfo.batteryMv} mV`} />
        <SettingsRow title="Font Version" rightText={deviceInfo.fontVersion} />
        <SettingsRow title="Hardware Color ID" rightText={String(deviceInfo.colorId)} />
        <SettingsRow title="Photo Face Slots" rightText={String(deviceInfo.photoSlots)} isLast />
      </SettingsGroup>

      <SettingsGroup title="Hardware Inventory (0x0001.17)">
        {hwEntries.map(([label, supported], idx) => (
          <SettingsRow
            key={label}
            title={label}
            isLast={idx === hwEntries.length - 1}
            rightElement={
              supported ? (
                <Ionicons name="checkmark-circle" size={19} color={COLORS.green} />
              ) : (
                <Ionicons name="remove-circle-outline" size={19} color={COLORS.inkMuted} />
              )
            }
          />
        ))}
      </SettingsGroup>

      <SettingsGroup title="Sensor Algorithm Versions (0x0021)">
        <SettingsRow title="Heart Rate" rightText={`v${sensorVersions.hr}`} />
        <SettingsRow title="SpO₂" rightText={`v${sensorVersions.spo2}`} />
        <SettingsRow title="Stress / HRV" rightText={`v${sensorVersions.stress} / v${sensorVersions.hrv}`} />
        <SettingsRow title="Pedometer / Sleep" rightText={`v${sensorVersions.pedo} / v${sensorVersions.sleep}`} />
        <SettingsRow title="GNSS" rightText={`v${sensorVersions.gnss}`} isLast />
      </SettingsGroup>

      <SettingsGroup
        title="Firmware Logs (0x0020)"
        footer="Log responses stream into General → Developer BLE Lab."
      >
        <SettingsRow
          icon="document-text-outline"
          iconBg={COLORS.grayIcon}
          title="Pull Normal Log"
          showChevron
          onPress={() => onPullLog(0)}
        />
        <SettingsRow
          icon="refresh-circle-outline"
          iconBg={COLORS.amber}
          title="Pull Reboot Log"
          showChevron
          onPress={() => onPullLog(1)}
        />
        <SettingsRow
          icon="bug-outline"
          iconBg={COLORS.red}
          title="Pull Coredump Log"
          showChevron
          isLast
          onPress={() => onPullLog(2)}
        />
      </SettingsGroup>
    </SubScreenShell>
  );
}

// ── Health Data Measurements ──────────────────────────────────────────────────

export function HealthScreen({
  goals,
  onRefreshGoals,
  onBack,
}: {
  goals: UserGoals;
  onRefreshGoals: () => void;
  onBack: () => void;
}) {
  const [hr, setHr] = useState(true);
  const [stress, setStress] = useState(true);
  const [spo2, setSpo2] = useState(false);

  return (
    <SubScreenShell
      title="Health Data Measurements"
      onBack={onBack}
      right={
        <TouchableOpacity onPress={onRefreshGoals}>
          <Ionicons name="refresh" size={20} color={COLORS.ink} />
        </TouchableOpacity>
      }
    >
      <SettingsGroup title="Daily Goals (0x0003)">
        <SettingsRow title="Steps" rightText={goals.steps.toLocaleString()} />
        <SettingsRow title="Active Calories" rightText={`${goals.calories} kcal`} />
        <SettingsRow title="Distance" rightText={`${(goals.distanceM / 1000).toFixed(1)} km`} />
        <SettingsRow title="Sleep Target" rightText={`${goals.sleepHours} hrs`} isLast />
      </SettingsGroup>

      <SettingsGroup title="Continuous Monitoring">
        <SettingsRow
          icon="heart"
          iconBg={COLORS.red}
          title="Heart Rate"
          subtitle="Measure every 5 minutes"
          switchValue={hr}
          onSwitchChange={setHr}
        />
        <SettingsRow
          icon="pulse"
          iconBg={COLORS.cyan}
          title="Stress"
          switchValue={stress}
          onSwitchChange={setStress}
        />
        <SettingsRow
          icon="water"
          iconBg={COLORS.blue}
          title="Blood Oxygen (SpO₂)"
          switchValue={spo2}
          onSwitchChange={setSpo2}
          isLast
        />
      </SettingsGroup>
    </SubScreenShell>
  );
}

// ── Compact Info Sub-Pages ────────────────────────────────────────────────────

export function SimpleInfoScreen({
  title,
  items,
  onBack,
}: {
  title: string;
  items: { label: string; value?: string; icon?: React.ComponentProps<typeof Ionicons>["name"]; bg?: string }[];
  onBack: () => void;
}) {
  return (
    <SubScreenShell title={title} onBack={onBack}>
      <SettingsGroup>
        {items.map((it, idx) => (
          <SettingsRow
            key={it.label}
            icon={it.icon}
            iconBg={it.bg ?? COLORS.grayIcon}
            title={it.label}
            rightText={it.value}
            isLast={idx === items.length - 1}
          />
        ))}
      </SettingsGroup>
    </SubScreenShell>
  );
}

const styles = StyleSheet.create({
  sliderRow: {
    flexDirection: "row",
    alignItems: "center",
    paddingHorizontal: 14,
    paddingVertical: 14,
    gap: 10,
  },
  slider: { flex: 1, height: 32 },
  helperText: {
    color: COLORS.inkSecondary,
    fontSize: 13,
    lineHeight: 19,
    marginBottom: 14,
    paddingHorizontal: 6,
  },
  whitePillBtn: {
    backgroundColor: "#F5F7FA",
    borderRadius: 999,
    paddingVertical: 15,
    alignItems: "center",
    marginTop: 10,
  },
  whitePillText: {
    color: "#090A0C",
    fontSize: 15,
    fontWeight: "600",
  },
  emptyWrap: {
    alignItems: "center",
    paddingTop: 90,
    paddingHorizontal: 12,
  },
  emptyIconCircle: {
    width: 112,
    height: 112,
    borderRadius: 56,
    backgroundColor: COLORS.card,
    alignItems: "center",
    justifyContent: "center",
    marginBottom: 18,
  },
  emptyHeading: {
    color: COLORS.ink,
    fontSize: 19,
    fontWeight: "600",
  },
  inputRow: { marginBottom: 12 },
  cityInput: {
    backgroundColor: COLORS.card,
    borderRadius: 16,
    paddingHorizontal: 16,
    paddingVertical: 14,
    color: COLORS.ink,
    fontSize: 15,
  },
  sectionHeading: {
    color: COLORS.ink,
    fontSize: 16,
    fontWeight: "600",
    marginBottom: 12,
    marginTop: 4,
  },
  photoRow: {
    flexDirection: "row",
    alignItems: "center",
    gap: 16,
    marginBottom: 24,
  },
  addPhotoCircle: {
    width: 108,
    height: 108,
    borderRadius: 54,
    backgroundColor: COLORS.card,
    alignItems: "center",
    justifyContent: "center",
    gap: 6,
  },
  addPhotoText: { color: COLORS.ink, fontSize: 11, fontWeight: "600" },
  photoDesc: {
    color: COLORS.inkSecondary,
    fontSize: 13,
    lineHeight: 19,
    flex: 1,
  },
  faceGrid: {
    flexDirection: "row",
    flexWrap: "wrap",
    justifyContent: "space-between",
    rowGap: 20,
  },
  faceGridItem: { width: "31%", alignItems: "center", gap: 6 },
  faceGridLabel: { color: COLORS.inkSecondary, fontSize: 12, fontWeight: "500" },
  nameCard: {
    backgroundColor: COLORS.card,
    borderRadius: 18,
    paddingHorizontal: 16,
    paddingVertical: 6,
    flexDirection: "row",
    alignItems: "center",
    marginBottom: 16,
  },
  nameInput: {
    flex: 1,
    color: COLORS.ink,
    fontSize: 16,
    fontWeight: "500",
    paddingVertical: 10,
  },
  storageCard: {
    backgroundColor: COLORS.card,
    borderRadius: 16,
    padding: 14,
    marginBottom: 20,
  },
  storageTrack: {
    height: 6,
    borderRadius: 3,
    backgroundColor: "rgba(255,255,255,0.08)",
    overflow: "hidden",
  },
  storageFill: {
    height: 6,
    borderRadius: 3,
    backgroundColor: COLORS.green,
  },
  deleteBadge: {
    position: "absolute",
    top: 2,
    right: 6,
    width: 22,
    height: 22,
    borderRadius: 11,
    backgroundColor: COLORS.red,
    alignItems: "center",
    justifyContent: "center",
  },
  miniBtn: {
    width: 30,
    height: 30,
    borderRadius: 10,
    backgroundColor: "rgba(255,255,255,0.08)",
    alignItems: "center",
    justifyContent: "center",
  },
  segmentWrap: {
    flexDirection: "row",
    backgroundColor: COLORS.card,
    borderRadius: 14,
    padding: 4,
    marginBottom: 16,
  },
  segmentBtn: {
    flex: 1,
    flexDirection: "row",
    gap: 6,
    paddingVertical: 9,
    borderRadius: 10,
    alignItems: "center",
    justifyContent: "center",
  },
  segmentBtnActive: {
    backgroundColor: "rgba(255,255,255,0.12)",
  },
  segmentText: {
    color: COLORS.inkSecondary,
    fontSize: 13,
    fontWeight: "600",
  },
  segmentTextActive: {
    color: COLORS.ink,
  },
  progressCard: {
    backgroundColor: COLORS.card,
    borderRadius: 16,
    padding: 14,
    marginBottom: 16,
    borderWidth: 1,
    borderColor: "rgba(59,130,246,0.35)",
  },
  otaCard: {
    paddingHorizontal: 16,
    paddingVertical: 14,
    gap: 8,
    borderTopWidth: StyleSheet.hairlineWidth,
    borderTopColor: "rgba(255,255,255,0.08)",
  },
  otaTitle: {
    color: COLORS.ink,
    fontSize: 15,
    fontWeight: "600",
  },
  otaNotes: {
    color: COLORS.inkSecondary,
    fontSize: 13,
    lineHeight: 18,
  },
  otaMeta: {
    color: COLORS.inkMuted,
    fontSize: 12,
  },
  otaBtn: {
    marginTop: 4,
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "center",
    gap: 8,
    backgroundColor: COLORS.green,
    paddingVertical: 11,
    borderRadius: 12,
  },
  otaBtnText: {
    color: "#090A0C",
    fontSize: 14,
    fontWeight: "700",
  },
  otaProgressWrap: {
    marginTop: 4,
    gap: 6,
  },
  otaProgressTrack: {
    height: 6,
    borderRadius: 3,
    backgroundColor: "rgba(255,255,255,0.12)",
    overflow: "hidden",
  },
  otaProgressFill: {
    height: "100%",
    borderRadius: 3,
    backgroundColor: COLORS.green,
  },
  otaProgressText: {
    color: COLORS.inkSecondary,
    fontSize: 12,
  },
  authCard: {
    backgroundColor: COLORS.card,
    borderRadius: 20,
    padding: 20,
    marginTop: 8,
  },
  authIconCircle: {
    width: 56,
    height: 56,
    borderRadius: 28,
    backgroundColor: "rgba(255,255,255,0.06)",
    alignItems: "center",
    justifyContent: "center",
    alignSelf: "center",
    marginBottom: 14,
  },
  authTitle: {
    color: COLORS.ink,
    fontSize: 17,
    fontWeight: "600",
    textAlign: "center",
    marginBottom: 6,
  },
  authSubtitle: {
    color: COLORS.inkSecondary,
    fontSize: 13,
    lineHeight: 19,
    textAlign: "center",
    marginBottom: 18,
  },
  authInput: {
    backgroundColor: "rgba(255,255,255,0.06)",
    borderRadius: 14,
    paddingHorizontal: 14,
    paddingVertical: 13,
    color: COLORS.ink,
    fontSize: 14,
    marginBottom: 10,
  },
  authError: {
    color: COLORS.red,
    fontSize: 12,
    marginBottom: 8,
    textAlign: "center",
  },
  storeHeaderRow: {
    flexDirection: "row",
    alignItems: "center",
    backgroundColor: COLORS.card,
    borderRadius: 14,
    paddingHorizontal: 14,
    paddingVertical: 10,
    marginBottom: 12,
    gap: 10,
  },
  searchInput: {
    backgroundColor: COLORS.card,
    borderRadius: 14,
    paddingHorizontal: 14,
    paddingVertical: 11,
    color: COLORS.ink,
    fontSize: 14,
    marginBottom: 12,
  },
  filterRow: {
    flexDirection: "row",
    gap: 8,
    marginBottom: 18,
  },
  catFilterRow: {
    flexDirection: "row",
    gap: 8,
    marginBottom: 10,
  },
  catPill: {
    flex: 1,
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "center",
    gap: 5,
    paddingVertical: 8,
    borderRadius: 12,
    backgroundColor: COLORS.card,
    borderWidth: 1,
    borderColor: "rgba(255,255,255,0.06)",
  },
  catPillActive: {
    backgroundColor: "rgba(59,130,246,0.16)",
    borderColor: "rgba(59,130,246,0.5)",
  },
  catText: {
    color: COLORS.inkSecondary,
    fontSize: 12,
    fontWeight: "600",
  },
  catTextActive: {
    color: COLORS.ink,
  },
  onlineThumbCustom: {
    borderColor: COLORS.blue,
  },
  customBadge: {
    position: "absolute",
    top: -4,
    alignSelf: "center",
    backgroundColor: COLORS.blue,
    paddingHorizontal: 6,
    paddingVertical: 1.5,
    borderRadius: 6,
    borderWidth: 1.5,
    borderColor: COLORS.bg,
  },
  customBadgeText: {
    color: "#FFFFFF",
    fontSize: 8,
    fontWeight: "800",
    letterSpacing: 0.4,
  },
  filterPill: {
    flexDirection: "row",
    alignItems: "center",
    gap: 5,
    paddingHorizontal: 12,
    paddingVertical: 7,
    borderRadius: 999,
    backgroundColor: COLORS.card,
  },
  iconInputRow: {
    flexDirection: "row",
    alignItems: "center",
    gap: 10,
    backgroundColor: "rgba(255,255,255,0.06)",
    borderRadius: 14,
    paddingHorizontal: 14,
    marginBottom: 10,
  },
  iconTextInput: {
    flex: 1,
    color: COLORS.ink,
    fontSize: 14,
    paddingVertical: 13,
  },
  rememberToggleRow: {
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    paddingVertical: 6,
    paddingHorizontal: 2,
    marginBottom: 8,
  },
  rememberToggleText: {
    color: COLORS.inkSecondary,
    fontSize: 13,
    fontWeight: "500",
  },
  whitePillBtnRow: {
    backgroundColor: "#F5F7FA",
    borderRadius: 999,
    paddingVertical: 15,
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "center",
    gap: 8,
    marginTop: 10,
  },
  searchWrap: {
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
    backgroundColor: COLORS.card,
    borderRadius: 14,
    paddingHorizontal: 14,
    marginBottom: 12,
  },
  searchFlexInput: {
    flex: 1,
    color: COLORS.ink,
    fontSize: 14,
    paddingVertical: 11,
  },
  filterPillActive: {
    backgroundColor: "#F5F7FA",
  },
  filterText: {
    color: COLORS.inkSecondary,
    fontSize: 12,
    fontWeight: "600",
  },
  filterTextActive: {
    color: "#090A0C",
  },
  onlineThumbWrap: {
    width: 96,
    height: 96,
    borderRadius: 48,
    backgroundColor: "#14161B",
    padding: 3,
    borderWidth: 1.5,
    borderColor: "rgba(255,255,255,0.12)",
  },
  onlineThumbInstalled: {
    borderColor: COLORS.green,
  },
  onlineThumbImg: {
    width: "100%",
    height: "100%",
    borderRadius: 45,
  },
  installedBadge: {
    position: "absolute",
    bottom: 0,
    right: 2,
    width: 20,
    height: 20,
    borderRadius: 10,
    backgroundColor: COLORS.green,
    alignItems: "center",
    justifyContent: "center",
    borderWidth: 2,
    borderColor: COLORS.bg,
  },
  onlineSizeLabel: {
    color: COLORS.inkMuted,
    fontSize: 10,
    marginTop: -2,
  },
});
