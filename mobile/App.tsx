import React, { useEffect, useState } from "react";
import { StyleSheet, Text, TouchableOpacity, View } from "react-native";
import { StatusBar } from "expo-status-bar";
import { SafeAreaProvider, SafeAreaView } from "react-native-safe-area-context";
import * as Haptics from "expo-haptics";
import {
  BleLogEntry,
  SIM_DEVICE_INFO,
  SIM_DIALS,
  SIM_GOALS,
  SIM_SCREEN,
  ScannedDevice,
  creekBle,
} from "./src/ble/creekBle";
import { ConnectModal } from "./src/components/ConnectModal";
import { DeviceInfo, ScreenSettings, UserGoals, hexToBytes } from "./src/protocol/creekProto";
import { ControlScreen } from "./src/screens/ControlScreen";
import { LabScreen } from "./src/screens/LabScreen";
import { StudioScreen } from "./src/screens/StudioScreen";
import { VitalsScreen } from "./src/screens/VitalsScreen";
import { COLORS, DIAL_PALETTES, WATCH_DEFAULTS } from "./src/theme";

type TabKey = "studio" | "control" | "vitals" | "lab";

const TABS: { key: TabKey; label: string }[] = [
  { key: "studio", label: "STUDIO" },
  { key: "control", label: "CONTROL" },
  { key: "vitals", label: "VITALS" },
  { key: "lab", label: "LAB" },
];

function MainApp() {
  const [tab, setTab] = useState<TabKey>("studio");
  const [connected, setConnected] = useState(false);
  const [simMode, setSimMode] = useState(true);
  const [deviceInfo, setDeviceInfo] = useState<DeviceInfo>(SIM_DEVICE_INFO);
  const [dials, setDials] = useState(SIM_DIALS.dials);
  const [activeDial, setActiveDial] = useState(WATCH_DEFAULTS.activeDial);
  const [screen, setScreen] = useState<ScreenSettings>(SIM_SCREEN);
  const [goals, setGoals] = useState<UserGoals>(SIM_GOALS);
  const [mtu, setMtu] = useState(WATCH_DEFAULTS.mtu);
  const [exploded, setExploded] = useState(false);
  const [wireframe, setWireframe] = useState(false);
  const [pulseTrigger, setPulseTrigger] = useState(0);
  const [statusMsg, setStatusMsg] = useState("");
  const [logs, setLogs] = useState<BleLogEntry[]>([]);
  const [connectOpen, setConnectOpen] = useState(false);
  const [connectBusy, setConnectBusy] = useState(false);
  const [connectStatus, setConnectStatus] = useState("");
  const [scanned, setScanned] = useState<ScannedDevice[]>([]);

  const accentColor = DIAL_PALETTES[activeDial]?.accent ?? COLORS.mint;

  useEffect(() => {
    const unsub = creekBle.onLog((entry) => {
      setLogs((prev) => [entry, ...prev].slice(0, 60));
    });
    return unsub;
  }, []);

  const flash = (msg: string) => {
    setStatusMsg(msg);
    setTimeout(() => setStatusMsg((cur) => (cur === msg ? "" : cur)), 3200);
  };

  const afterConnected = async () => {
    setConnected(true);
    setSimMode(false);
    setPulseTrigger((n) => n + 1);
    setConnectOpen(false);
    creekBle.stopScan();
    flash("Connected live to Btalk 3 GPS");
    const [info, d, s, g, m] = await Promise.all([
      creekBle.getDeviceInfo(),
      creekBle.getDials(),
      creekBle.getScreen(),
      creekBle.getUserGoals(),
      creekBle.getMtu(),
    ]);
    setDeviceInfo(info);
    setDials(d.dials);
    if (d.active) setActiveDial(d.active);
    setScreen(s);
    setGoals(g);
    setMtu(m);
  };

  const startRadar = () => {
    setScanned([]);
    setConnectStatus("Scanning nearby Bluetooth devices…");
    creekBle.scanDevices((list) => setScanned(list));
  };

  const handleToggleConnect = () => {
    setConnectStatus(connected ? "Connected live to watch" : "");
    setConnectOpen(true);
    if (!connected) startRadar();
  };

  const handleCloseConnect = () => {
    creekBle.stopScan();
    setConnectOpen(false);
  };

  const handleQuickConnect = async () => {
    setConnectBusy(true);
    setConnectStatus("Trying connected → direct MAC → scan…");
    const ok = await creekBle.connectSmart(WATCH_DEFAULTS.mac);
    setConnectBusy(false);
    if (ok) {
      await afterConnected();
    } else {
      setConnectStatus("Not found yet. Pick from Nearby Devices below or close FitBeing.");
      startRadar();
    }
  };

  const handleSelectDevice = async (deviceId: string) => {
    setConnectBusy(true);
    setConnectStatus(`Connecting to ${deviceId}…`);
    const ok = await creekBle.connectById(deviceId);
    setConnectBusy(false);
    if (ok) {
      await afterConnected();
    } else {
      setConnectStatus("Could not connect to that device. Try again.");
    }
  };

  const handleDisconnect = async () => {
    await creekBle.disconnect();
    setConnected(false);
    setSimMode(true);
    setConnectStatus("Disconnected · SIM mode active");
    flash("Disconnected · SIM mode active");
  };

  const handleRefresh = async () => {
    const [info, d, s, g, m] = await Promise.all([
      creekBle.getDeviceInfo(),
      creekBle.getDials(),
      creekBle.getScreen(),
      creekBle.getUserGoals(),
      creekBle.getMtu(),
    ]);
    setDeviceInfo(info);
    setDials(d.dials);
    if (d.active) setActiveDial(d.active);
    setScreen(s);
    setGoals(g);
    setMtu(m);
    setPulseTrigger((n) => n + 1);
    flash(connected ? "Live telemetry refreshed" : "SIM telemetry refreshed");
  };

  const handleRefreshGoals = async () => {
    const g = await creekBle.getUserGoals();
    setGoals(g);
    setPulseTrigger((n) => n + 1);
    flash(connected ? "Goals synced (0x0003)" : "SIM: goals refreshed");
  };

  const handleSetAlarm = async (opts: { hour: number; minute: number; enabled: boolean }) => {
    await creekBle.setAlarm(opts);
    setPulseTrigger((n) => n + 1);
    flash("Alarm sent (0x0007)");
  };

  const handleSetDisturb = async (opts: {
    enabled: boolean;
    startHour: number;
    startMinute: number;
    endHour: number;
    endMinute: number;
  }) => {
    await creekBle.setDisturb(opts);
    setPulseTrigger((n) => n + 1);
    flash("DND schedule applied (0x0008)");
  };

  const handleSyncTime = async () => {
    await creekBle.syncTime();
    setPulseTrigger((n) => n + 1);
    flash(connected ? "Time synced to watch" : "SIM: time sync frame logged");
  };

  const handleFindWatch = async () => {
    await creekBle.findWatch();
    setPulseTrigger((n) => n + 1);
    flash(connected ? "Find watch pulse sent" : "SIM: find-watch pulse logged");
  };

  const handleSelectDial = async (name: string) => {
    setActiveDial(name);
    await creekBle.setDial(name);
    setPulseTrigger((n) => n + 1);
    flash(`Dial → ${DIAL_PALETTES[name]?.label ?? name}`);
  };

  const handleApplyScreen = async (next: ScreenSettings) => {
    setScreen(next);
    await creekBle.setScreen(next);
    flash("Screen settings applied (0x0009)");
  };

  const handleSendNotify = async () => {
    await creekBle.sendTestNotification("LEOPARD // OS", "Connected from Android 3D app");
    flash("Test notification sent (0x0113)");
  };

  const handlePushWeather = async () => {
    await creekBle.pushWeather(22, 26, 16, "Local");
    flash("Weather pushed (0x0012)");
  };

  const handleToggleSim = () => {
    const next = !simMode;
    creekBle.setSimMode(next);
    setSimMode(next);
    if (next) setConnected(false);
  };

  const handleRunRaw = async (cmdId: number, payloadHex: string) => {
    await creekBle.sendRaw(cmdId, payloadHex ? hexToBytes(payloadHex) : new Uint8Array(0));
  };

  return (
    <SafeAreaView style={styles.root} edges={["top"]}>
      <StatusBar style="light" />
      <View style={styles.body}>
        {tab === "studio" && (
          <StudioScreen
            accentColor={accentColor}
            activeDial={activeDial}
            deviceInfo={deviceInfo}
            mtu={mtu}
            connected={connected}
            simMode={simMode}
            exploded={exploded}
            wireframe={wireframe}
            pulseTrigger={pulseTrigger}
            onToggleConnect={handleToggleConnect}
            onToggleExplode={() => setExploded((v) => !v)}
            onToggleWire={() => setWireframe((v) => !v)}
            onPulse={() => setPulseTrigger((n) => n + 1)}
            onSyncTime={handleSyncTime}
            onFindWatch={handleFindWatch}
            onRefresh={handleRefresh}
            statusMsg={statusMsg}
          />
        )}
        {tab === "control" && (
          <ControlScreen
            dials={dials}
            activeDial={activeDial}
            accentColor={accentColor}
            screen={screen}
            onSelectDial={handleSelectDial}
            onApplyScreen={handleApplyScreen}
            onSendNotify={handleSendNotify}
            onPushWeather={handlePushWeather}
          />
        )}
        {tab === "vitals" && (
          <VitalsScreen
            goals={goals}
            accentColor={accentColor}
            pulseTrigger={pulseTrigger}
            onRefreshGoals={handleRefreshGoals}
            onSetAlarm={handleSetAlarm}
            onSetDisturb={handleSetDisturb}
          />
        )}
        {tab === "lab" && (
          <LabScreen
            logs={logs}
            simMode={simMode}
            accentColor={accentColor}
            onToggleSim={handleToggleSim}
            onRunRaw={handleRunRaw}
            onClearLogs={() => setLogs([])}
          />
        )}
      </View>

      {/* Floating Glass Bottom Pill Dock */}
      <ConnectModal
        visible={connectOpen}
        connected={connected}
        simMode={simMode}
        accentColor={accentColor}
        busy={connectBusy}
        statusText={connectStatus}
        devices={scanned}
        onClose={handleCloseConnect}
        onQuickConnect={handleQuickConnect}
        onRescan={startRadar}
        onSelectDevice={handleSelectDevice}
        onDisconnect={handleDisconnect}
        onToggleSim={() => {
          handleToggleSim();
          setConnectOpen(false);
          creekBle.stopScan();
        }}
      />

      <View style={styles.dockWrap} pointerEvents="box-none">
        <View style={styles.dock}>
          {TABS.map((t) => {
            const active = tab === t.key;
            return (
              <TouchableOpacity
                key={t.key}
                activeOpacity={0.78}
                onPress={() => {
                  Haptics.selectionAsync().catch(() => {});
                  setTab(t.key);
                }}
                style={[
                  styles.dockItem,
                  active && { backgroundColor: accentColor },
                ]}
              >
                <Text style={[styles.dockLabel, active && styles.dockLabelActive]}>
                  {t.label}
                </Text>
              </TouchableOpacity>
            );
          })}
        </View>
      </View>
    </SafeAreaView>
  );
}

export default function App() {
  return (
    <SafeAreaProvider>
      <MainApp />
    </SafeAreaProvider>
  );
}

const styles = StyleSheet.create({
  root: { flex: 1, backgroundColor: COLORS.void },
  body: { flex: 1 },
  dockWrap: {
    position: "absolute",
    left: 20,
    right: 20,
    bottom: 22,
    alignItems: "center",
  },
  dock: {
    flexDirection: "row",
    width: "100%",
    padding: 6,
    borderRadius: 999,
    borderWidth: 1,
    borderColor: COLORS.hairlineBright,
    backgroundColor: "rgba(10, 12, 18, 0.88)",
    gap: 4,
  },
  dockItem: {
    flex: 1,
    paddingVertical: 12,
    borderRadius: 999,
    alignItems: "center",
  },
  dockLabel: {
    color: COLORS.muted,
    fontSize: 10,
    fontWeight: "900",
    letterSpacing: 1.5,
  },
  dockLabelActive: {
    color: COLORS.void,
  },
});
