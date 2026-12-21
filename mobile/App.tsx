import React, { useEffect, useState } from "react";
import { BackHandler, StyleSheet } from "react-native";
import { Ionicons } from "@expo/vector-icons";
import { useFonts } from "expo-font";
import { StatusBar } from "expo-status-bar";
import { SafeAreaProvider, SafeAreaView } from "react-native-safe-area-context";
import {
  CloudSession,
  FirmwareUpdateInfo,
  OnlineDial,
  checkFirmwareUpdate,
  clearCloudAuth,
  downloadAndExtractFirmwareOta,
  downloadDialZip,
  fetchGitHubDials,
  fetchOnlineDials,
  loadCloudAuth,
  loginFitBeing,
  resolveDialCatalogMeta,
  saveCloudAuth,
} from "./src/cloud/fitbeingCloud";
import { CloudAuthModal } from "./src/components/CloudAuthModal";
import { compileDialZipToBin } from "./src/protocol/dialCompiler";
import {
  BleLogEntry,
  SIM_APP_LIST,
  SIM_BUTTON_CROWN,
  SIM_CONTACTS,
  SIM_DEVICE_INFO,
  SIM_DIALS,
  SIM_FOCUS_MODE,
  SIM_GOALS,
  SIM_MENSTRUATION,
  SIM_QUICK_CARDS,
  SIM_SCREEN,
  SIM_SENSOR_VERSIONS,
  SIM_SOS_CONTACTS,
  SIM_STANDING_REMIND,
  SIM_WATCH_LANGUAGE,
  SIM_WORLD_TIME,
  ScannedDevice,
  creekBle,
} from "./src/ble/creekBle";
import { ConnectModal } from "./src/components/ConnectModal";
import {
  ButtonCrownState,
  ContactsState,
  DeviceInfo,
  FocusModeState,
  LogTranType,
  MenstruationState,
  QuickCardsState,
  ScreenSettings,
  SensorAlgoVersions,
  StandingRemindState,
  SystemAction,
  UserGoals,
  WatchAppListReply,
  WorldTimeState,
  hexToBytes,
} from "./src/protocol/creekProto";
import {
  ButtonCrownScreen,
  ContactsScreen,
  LanguageScreen,
  QuickCardsScreen,
  RemindersScreen,
  WorldClockScreen,
} from "./src/screens/WatchFeaturesScreens";
import { DeviceHubScreen, RouteKey } from "./src/screens/DeviceHubScreen";
import { LabScreen } from "./src/screens/LabScreen";
import {
  AlarmsScreen,
  AppMenuScreen,
  DiagnosticsScreen,
  DisplayScreen,
  FacesGalleryScreen,
  FocusScreen,
  GeneralScreen,
  HealthScreen,
  NotificationsScreen,
  SimpleInfoScreen,
  WeatherScreen,
} from "./src/screens/SubScreens";
import { COLORS, DIAL_PALETTES, WATCH_DEFAULTS } from "./src/theme";

function MainApp() {
  const [route, setRoute] = useState<RouteKey>("hub");
  const [watchName, setWatchName] = useState(WATCH_DEFAULTS.name);
  const [connected, setConnected] = useState(false);
  const [simMode, setSimMode] = useState(true);
  const [deviceInfo, setDeviceInfo] = useState<DeviceInfo>(SIM_DEVICE_INFO);
  const [dials, setDials] = useState(SIM_DIALS.dials);
  const [totalBytes, setTotalBytes] = useState(SIM_DIALS.totalBytes);
  const [freeBytes, setFreeBytes] = useState(SIM_DIALS.freeBytes);
  const [activeDial, setActiveDial] = useState(WATCH_DEFAULTS.activeDial);
  const [screen, setScreen] = useState<ScreenSettings>(SIM_SCREEN);
  const [goals, setGoals] = useState<UserGoals>(SIM_GOALS);
  const [appList, setAppList] = useState<WatchAppListReply>(SIM_APP_LIST);
  const [sensorVersions, setSensorVersions] = useState<SensorAlgoVersions>(SIM_SENSOR_VERSIONS);
  const [quickCards, setQuickCards] = useState<QuickCardsState>(SIM_QUICK_CARDS);
  const [buttonCrown, setButtonCrown] = useState<ButtonCrownState>(SIM_BUTTON_CROWN);
  const [focusMode, setFocusMode] = useState<FocusModeState>(SIM_FOCUS_MODE);
  const [standingRemind, setStandingRemind] = useState<StandingRemindState>(SIM_STANDING_REMIND);
  const [worldTime, setWorldTime] = useState<WorldTimeState>(SIM_WORLD_TIME);
  const [watchLangId, setWatchLangId] = useState<number>(SIM_WATCH_LANGUAGE.curLanguage);
  const [contacts, setContacts] = useState<ContactsState>(SIM_CONTACTS);
  const [sosContacts, setSosContacts] = useState<ContactsState>(SIM_SOS_CONTACTS);
  const [menstruation, setMenstruation] = useState<MenstruationState>(SIM_MENSTRUATION);
  const [exploded, setExploded] = useState(false);
  const [pulseTrigger, setPulseTrigger] = useState(0);
  const [statusMsg, setStatusMsg] = useState("");
  const [agpsUpdatedText, setAgpsUpdatedText] = useState("Ready · UC6228CI");
  const [weatherSyncedText, setWeatherSyncedText] = useState("Tap to sync");
  const [logs, setLogs] = useState<BleLogEntry[]>([]);
  const [connectOpen, setConnectOpen] = useState(false);
  const [connectBusy, setConnectBusy] = useState(false);
  const [connectStatus, setConnectStatus] = useState("");
  const [scanned, setScanned] = useState<ScannedDevice[]>([]);
  const [authOpen, setAuthOpen] = useState(false);
  const [cloudSession, setCloudSession] = useState<CloudSession | null>(null);
  const [onlineDials, setOnlineDials] = useState<OnlineDial[]>([]);
  const [githubDials, setGithubDials] = useState<OnlineDial[]>([]);
  const [githubLoading, setGithubLoading] = useState(false);
  const [githubError, setGithubError] = useState("");
  const [installProgress, setInstallProgress] = useState<{
    dialName: string;
    stage: string;
    pct: number;
  } | null>(null);

  // Explicitly ensure Ionicons font is loaded in release builds
  useFonts(Ionicons.font);

  const accentColor = DIAL_PALETTES[activeDial]?.accent ?? COLORS.lime;

  useEffect(() => {
    return creekBle.onLog((entry) => {
      setLogs((prev) => [entry, ...prev].slice(0, 60));
    });
  }, []);

  // Preload public GitHub watch face catalog on launch so installed faces show real names & previews
  useEffect(() => {
    let cancelled = false;
    setGithubLoading(true);
    fetchGitHubDials()
      .then((list) => {
        if (!cancelled) {
          setGithubDials(list);
          setGithubError("");
        }
      })
      .catch((e: any) => {
        if (!cancelled) setGithubError(e?.message || "Failed to load GitHub catalog");
      })
      .finally(() => {
        if (!cancelled) setGithubLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, []);

  // Auto-restore encrypted FitBeing Cloud session & preload watch face catalog
  useEffect(() => {
    let cancelled = false;
    (async () => {
      const saved = await loadCloudAuth();
      if (!saved || cancelled) return;
      setCloudSession({
        email: saved.email,
        token: saved.token,
        domain: saved.domain,
        countryCode: saved.countryCode,
      });
      try {
        const list = await fetchOnlineDials(
          saved.token,
          saved.domain,
          WATCH_DEFAULTS.deviceId
        );
        if (!cancelled) setOnlineDials(list);
      } catch {
        // Token may be expired — silently refresh if password was saved
        if (saved.password && !cancelled) {
          const refreshed = await loginFitBeing(saved.email, saved.password);
          if (refreshed.ok && refreshed.session && !cancelled) {
            setCloudSession(refreshed.session);
            await saveCloudAuth({
              email: refreshed.session.email,
              password: saved.password,
              token: refreshed.session.token,
              domain: refreshed.session.domain,
              countryCode: refreshed.session.countryCode,
            });
            try {
              const list = await fetchOnlineDials(
                refreshed.session.token,
                refreshed.session.domain,
                WATCH_DEFAULTS.deviceId
              );
              if (!cancelled) setOnlineDials(list);
            } catch {
              // ignore
            }
          }
        }
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  useEffect(() => {
    const sub = BackHandler.addEventListener("hardwareBackPress", () => {
      if (authOpen) {
        setAuthOpen(false);
        return true;
      }
      if (connectOpen) {
        creekBle.stopScan();
        setConnectOpen(false);
        return true;
      }
      if (route === "lab" || route === "diagnostics") {
        setRoute("general");
        return true;
      }
      if (route !== "hub") {
        setRoute("hub");
        return true;
      }
      return false;
    });
    return () => sub.remove();
  }, [route, connectOpen, authOpen]);

  const flash = (msg: string) => {
    setStatusMsg(msg);
    setTimeout(() => setStatusMsg((cur) => (cur === msg ? "" : cur)), 3200);
  };

  const refreshAll = async (silent = false) => {
    const [info, d, s, g, al] = await Promise.all([
      creekBle.getDeviceInfo(),
      creekBle.getDials(),
      creekBle.getScreen(),
      creekBle.getUserGoals(),
      creekBle.getAppList(),
    ]);
    setDeviceInfo(info);
    setDials(d.dials);
    setTotalBytes(d.totalBytes);
    setFreeBytes(d.freeBytes);
    if (d.active) setActiveDial(d.active);
    setScreen(s);
    setGoals(g);
    setAppList(al);
    setPulseTrigger((n) => n + 1);
    if (!silent) flash(connected ? "Synced with watch" : "Simulated telemetry refreshed");
  };

  const afterConnected = async () => {
    setConnected(true);
    setSimMode(false);
    setConnectOpen(false);
    creekBle.stopScan();
    flash("Connected to watch");
    await refreshAll(true);
  };

  const startRadar = () => {
    setScanned([]);
    setConnectStatus("Scanning nearby Bluetooth devices…");
    creekBle.scanDevices((list) => setScanned(list));
  };

  const handleOpenConnect = () => {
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
      setConnectStatus("Watch not found yet. Pick it below or close FitBeing.");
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
    setConnectStatus("Disconnected · Sim Mode active");
    flash("Disconnected");
  };

  const handleToggleSim = () => {
    const next = !simMode;
    creekBle.setSimMode(next);
    setSimMode(next);
    if (next) setConnected(false);
  };

  const handleSelectDial = async (name: string) => {
    setActiveDial(name);
    await creekBle.setDial(name);
    setPulseTrigger((n) => n + 1);
    const label =
      resolveDialCatalogMeta(name, githubDials, onlineDials)?.label ??
      DIAL_PALETTES[name]?.label ??
      name.replace(/\.bin$/i, "");
    flash(`Watch face → ${label}`);
  };

  const handleApplyScreen = async (next: ScreenSettings) => {
    setScreen(next);
    await creekBle.setScreen(next);
    flash("Display settings updated");
  };

  const handleSyncTime = async () => {
    await creekBle.syncTime();
    setPulseTrigger((n) => n + 1);
    flash(connected ? "Time synced" : "Sim: time sync sent");
  };

  const handleFindWatch = async () => {
    await creekBle.findWatch();
    setPulseTrigger((n) => n + 1);
    flash(connected ? "Ringing watch…" : "Sim: find watch sent");
  };

  const handleUpdateAgps = () => {
    const now = new Date();
    setAgpsUpdatedText(now.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }));
    flash("AGPS check triggered (UC6228CI)");
  };

  const handleSyncWeather = async (city: string) => {
    await creekBle.pushWeather(22, 26, 16, city);
    setWeatherSyncedText(new Date().toLocaleString());
    flash(`Weather synced for ${city}`);
  };

  const handleSendTestNotify = async () => {
    await creekBle.sendTestNotification(watchName, "Connected cleanly (remindType 14)");
    flash("Test notification sent");
  };

  const handleSetAlarm = async (opts: {
    alarmId: number;
    hour: number;
    minute: number;
    enabled: boolean;
  }) => {
    await creekBle.setAlarm(opts);
    flash("Alarm updated (0x0007)");
  };

  const handleApplyDnd = async (enabled: boolean) => {
    await creekBle.setDisturb({
      enabled,
      startHour: 23,
      startMinute: 0,
      endHour: 7,
      endMinute: 0,
    });
    flash(enabled ? "Scheduled DND enabled" : "Scheduled DND disabled");
  };

  const handleDeleteDial = async (name: string) => {
    await creekBle.deleteDial(name);
    setDials((prev) => prev.filter((d) => d.name !== name));
    flash(`Deleted ${name}`);
  };

  const handleCloudLogin = async (
    email: string,
    password: string,
    remember = true
  ): Promise<{ ok: boolean; message: string }> => {
    const res = await loginFitBeing(email, password);
    if (!res.ok || !res.session) {
      return { ok: false, message: res.message };
    }
    setCloudSession(res.session);
    if (remember) {
      await saveCloudAuth({
        email: res.session.email,
        password,
        token: res.session.token,
        domain: res.session.domain,
        countryCode: res.session.countryCode,
      });
    } else {
      await clearCloudAuth();
    }
    try {
      const list = await fetchOnlineDials(
        res.session.token,
        res.session.domain,
        deviceInfo.deviceId || WATCH_DEFAULTS.deviceId
      );
      setOnlineDials(list);
      flash(`Loaded ${list.length} watch faces`);
    } catch (err) {
      flash(err instanceof Error ? err.message : "Failed to load catalog");
    }
    return { ok: true, message: res.message };
  };

  const handleCloudLogout = () => {
    setCloudSession(null);
    setOnlineDials([]);
    clearCloudAuth().catch(() => {});
    flash("Signed out of FitBeing Cloud");
  };

  const handleRefreshOnlineDials = async () => {
    if (!cloudSession) return;
    try {
      const list = await fetchOnlineDials(
        cloudSession.token,
        cloudSession.domain,
        deviceInfo.deviceId || WATCH_DEFAULTS.deviceId
      );
      setOnlineDials(list);
      flash(`Refreshed ${list.length} watch faces`);
    } catch (err) {
      flash(err instanceof Error ? err.message : "Catalog refresh failed");
    }
  };

  const handleRefreshGitHubDials = async () => {
    setGithubLoading(true);
    setGithubError("");
    try {
      const list = await fetchGitHubDials();
      setGithubDials(list);
      flash(`Loaded ${list.length} faces from GitHub`);
    } catch (err) {
      const msg = err instanceof Error ? err.message : "Failed to load GitHub catalog";
      setGithubError(msg);
      flash(msg);
    } finally {
      setGithubLoading(false);
    }
  };

  const handleInstallOnlineDial = async (dial: OnlineDial) => {
    if (installProgress) return;
    try {
      setInstallProgress({ dialName: dial.name, stage: "Downloading package…", pct: 5 });
      const zipBytes = await downloadDialZip(dial.packageUrl, (p) => {
        setInstallProgress({
          dialName: dial.name,
          stage: "Downloading package…",
          pct: Math.round(p * 0.25),
        });
      });

      setInstallProgress({ dialName: dial.name, stage: "Compiling dial assets…", pct: 30 });
      await new Promise((r) => setTimeout(r, 16));
      const compiled = compileDialZipToBin(zipBytes, (stage) => {
        setInstallProgress({ dialName: dial.name, stage, pct: 35 });
      });

      await creekBle.uploadDial(compiled.bin, (pct, stage) => {
        setInstallProgress({
          dialName: dial.name,
          stage,
          pct: 40 + Math.round(pct * 0.6),
        });
      });

      setInstallProgress(null);
      flash(`Installed ${dial.name}`);
      const updated = await creekBle.getDials();
      setDials(updated.dials);
      setTotalBytes(updated.totalBytes);
      setFreeBytes(updated.freeBytes);
      if (updated.active) setActiveDial(updated.active);
    } catch (err) {
      setInstallProgress(null);
      flash(err instanceof Error ? err.message : "Install failed");
    }
  };

  const handleSystemAction = async (action: SystemAction) => {
    await creekBle.systemAction(action);
    flash(`System command '${action}' sent (0x0006)`);
  };

  const handlePullLog = async (logType: LogTranType) => {
    await creekBle.requestLog(logType);
    flash("Log request sent — check Developer BLE Lab");
    setRoute("lab");
  };

  const handleRunRaw = async (cmdId: number, payloadHex: string) => {
    await creekBle.sendRaw(cmdId, payloadHex ? hexToBytes(payloadHex) : new Uint8Array(0));
  };

  return (
    <SafeAreaView style={styles.root} edges={["top", "bottom"]}>
      <StatusBar style="light" />

      {route === "hub" && (
        <DeviceHubScreen
          watchName={watchName}
          accentColor={accentColor}
          deviceInfo={deviceInfo}
          dials={dials}
          activeDial={activeDial}
          githubDials={githubDials}
          onlineDials={onlineDials}
          connected={connected}
          simMode={simMode}
          exploded={exploded}
          pulseTrigger={pulseTrigger}
          agpsUpdatedText={agpsUpdatedText}
          statusMsg={statusMsg}
          cloudEmail={cloudSession?.email ?? null}
          onOpenAuth={() => setAuthOpen(true)}
          onNavigate={(next) => {
            setRoute(next);
            if (next === "appmenu") {
              creekBle.getAppList().then(setAppList).catch(() => {});
            } else if (next === "quickcards") {
              creekBle.getQuickCards().then(setQuickCards).catch(() => {});
            } else if (next === "crown") {
              creekBle.getButtonCrown().then(setButtonCrown).catch(() => {});
            } else if (next === "focus") {
              creekBle.getFocusMode().then(setFocusMode).catch(() => {});
            } else if (next === "reminders") {
              Promise.all([creekBle.getStandingRemind(), creekBle.getMenstruation()])
                .then(([s, m]) => {
                  setStandingRemind(s);
                  setMenstruation(m);
                })
                .catch(() => {});
            } else if (next === "worldclock") {
              creekBle.getWorldTime().then(setWorldTime).catch(() => {});
            } else if (next === "language") {
              creekBle.getWatchLanguage().then((l) => setWatchLangId(l.curLanguage)).catch(() => {});
            } else if (next === "contacts") {
              Promise.all([creekBle.getContacts(), creekBle.getSosContacts()])
                .then(([c, s]) => {
                  setContacts(c);
                  setSosContacts(s);
                })
                .catch(() => {});
            }
          }}
          onOpenConnect={handleOpenConnect}
          onSyncAll={() => refreshAll(false)}
          onToggleExplode={() => setExploded((v) => !v)}
          onSelectDial={handleSelectDial}
          onUpdateAgps={handleUpdateAgps}
          onFindWatch={handleFindWatch}
        />
      )}

      {route === "faces" && (
        <FacesGalleryScreen
          dials={dials}
          activeDial={activeDial}
          totalBytes={totalBytes}
          freeBytes={freeBytes}
          cloudSession={cloudSession}
          onlineDials={onlineDials}
          githubDials={githubDials}
          githubLoading={githubLoading}
          githubError={githubError}
          installProgress={installProgress}
          onCloudLogin={handleCloudLogin}
          onCloudLogout={handleCloudLogout}
          onRefreshOnlineDials={handleRefreshOnlineDials}
          onRefreshGitHubDials={handleRefreshGitHubDials}
          onInstallOnlineDial={handleInstallOnlineDial}
          onSelectDial={handleSelectDial}
          onDeleteDial={handleDeleteDial}
          onBack={() => setRoute("hub")}
        />
      )}

      {route === "appmenu" && (
        <AppMenuScreen
          appList={appList}
          status={statusMsg}
          onRefresh={async () => {
            const al = await creekBle.getAppList();
            setAppList(al);
            flash(connected ? "App list synced from watch" : "Sim: app list refreshed");
          }}
          onSave={async (ids) => {
            setAppList((p) => ({ ...p, appIds: ids }));
            await creekBle.setAppList(ids);
            flash("App menu saved (0x0026)");
          }}
          onBack={() => setRoute("hub")}
        />
      )}

      {route === "diagnostics" && (
        <DiagnosticsScreen
          deviceInfo={deviceInfo}
          sensorVersions={sensorVersions}
          onRefresh={async () => {
            const [info, sv] = await Promise.all([
              creekBle.getDeviceInfo(),
              creekBle.getSensorVersions(),
            ]);
            setDeviceInfo(info);
            setSensorVersions(sv);
          }}
          onPullLog={handlePullLog}
          onBack={() => setRoute("general")}
        />
      )}

      {route === "display" && (
        <DisplayScreen
          screen={screen}
          onApply={handleApplyScreen}
          onBack={() => setRoute("hub")}
        />
      )}

      {route === "notifications" && (
        <NotificationsScreen
          onSendTest={handleSendTestNotify}
          onBack={() => setRoute("hub")}
        />
      )}

      {route === "focus" && (
        <FocusScreen
          focusMode={focusMode}
          onApplyDnd={handleApplyDnd}
          onApplyFocus={(next) => {
            setFocusMode(next);
            void creekBle.setFocusMode(next);
          }}
          onBack={() => setRoute("hub")}
        />
      )}

      {route === "quickcards" && (
        <QuickCardsScreen
          state={quickCards}
          onRefresh={async () => setQuickCards(await creekBle.getQuickCards())}
          onSave={async (cards) => {
            await creekBle.setQuickCards(cards);
            setQuickCards((prev) => ({ ...prev, cards }));
          }}
          onBack={() => setRoute("hub")}
        />
      )}

      {route === "crown" && (
        <ButtonCrownScreen
          state={buttonCrown}
          onRefresh={async () => setButtonCrown(await creekBle.getButtonCrown())}
          onSave={async (next) => {
            await creekBle.setButtonCrown(next);
            setButtonCrown(next);
          }}
          onBack={() => setRoute("hub")}
        />
      )}

      {route === "contacts" && (
        <ContactsScreen
          contacts={contacts}
          sosContacts={sosContacts}
          onRefresh={async () => {
            const [c, s] = await Promise.all([creekBle.getContacts(), creekBle.getSosContacts()]);
            setContacts(c);
            setSosContacts(s);
          }}
          onSaveContacts={async (items) => {
            await creekBle.setContacts(items);
            setContacts((prev) => ({ ...prev, items }));
          }}
          onSaveSos={async (items) => {
            await creekBle.setSosContacts(items);
            setSosContacts((prev) => ({ ...prev, items }));
          }}
          onBack={() => setRoute("hub")}
        />
      )}

      {route === "language" && (
        <LanguageScreen
          currentLangId={watchLangId}
          onSave={async (langId) => {
            await creekBle.setWatchLanguage(langId);
            setWatchLangId(langId);
          }}
          onBack={() => setRoute("hub")}
        />
      )}

      {route === "alarms" && (
        <AlarmsScreen onSetAlarm={handleSetAlarm} onBack={() => setRoute("hub")} />
      )}

      {route === "weather" && (
        <WeatherScreen
          lastSynced={weatherSyncedText}
          onSyncWeather={handleSyncWeather}
          onBack={() => setRoute("hub")}
        />
      )}

      {route === "general" && (
        <GeneralScreen
          watchName={watchName}
          firmwareVersion={deviceInfo.firmwareVersion}
          cloudSession={cloudSession}
          watchBattery={deviceInfo.batteryPct}
          isConnected={connected}
          simMode={simMode}
          onOpenSignIn={() => setAuthOpen(true)}
          onCheckFirmware={async (recoverFlag = 0) => {
            if (!cloudSession) {
              throw new Error("Sign in to FitBeing Cloud first");
            }
            return checkFirmwareUpdate(cloudSession, {
              firmwareId: WATCH_DEFAULTS.deviceId,
              currentVersion: deviceInfo.firmwareVersion,
              macId: WATCH_DEFAULTS.mac,
              recoverFlag,
            });
          }}
          onInstallFirmware={async (info: FirmwareUpdateInfo, onProgress) => {
            onProgress(2, "Downloading firmware zip…");
            const { fileName, otaBytes } = await downloadAndExtractFirmwareOta(
              info.firmwareUrl,
              info.otaFileName,
              (pct) => onProgress(Math.max(2, Math.round(pct * 0.25)), `Downloading firmware ${pct}%…`)
            );
            onProgress(26, `Verified ${fileName} (0x0fda). Flashing…`);
            await creekBle.uploadFirmwareOta(otaBytes, fileName, (pct, stage) => {
              const mapped = 26 + Math.round(pct * 0.74);
              onProgress(Math.min(100, mapped), stage);
            });
          }}
          onRenameWatch={setWatchName}
          onSyncTime={handleSyncTime}
          onOpenDiagnostics={async () => {
            setRoute("diagnostics");
            setSensorVersions(await creekBle.getSensorVersions());
          }}
          onOpenLab={() => setRoute("lab")}
          onSystemAction={handleSystemAction}
          onBack={() => setRoute("hub")}
        />
      )}

      {route === "health" && (
        <HealthScreen
          goals={goals}
          onRefreshGoals={async () => {
            setGoals(await creekBle.getUserGoals());
          }}
          onBack={() => setRoute("hub")}
        />
      )}

      {route === "reminders" && (
        <RemindersScreen
          standing={standingRemind}
          menstruation={menstruation}
          onRefresh={async () => {
            const [s, m] = await Promise.all([
              creekBle.getStandingRemind(),
              creekBle.getMenstruation(),
            ]);
            setStandingRemind(s);
            setMenstruation(m);
          }}
          onSaveStanding={async (s) => {
            await creekBle.setStandingRemind(s);
            setStandingRemind(s);
          }}
          onSaveMenstruation={async (m) => {
            await creekBle.setMenstruation(m);
            setMenstruation(m);
          }}
          onBack={() => setRoute("hub")}
        />
      )}

      {route === "workouts" && (
        <SimpleInfoScreen
          title="Workouts"
          onBack={() => setRoute("hub")}
          items={[
            { label: "Supported Sport Modes", value: "0x0015", icon: "barbell-outline", bg: COLORS.green },
            { label: "GNSS Module", value: WATCH_DEFAULTS.gnss, icon: "navigate-outline", bg: COLORS.blue },
            { label: "Display", value: WATCH_DEFAULTS.display, icon: "phone-portrait-outline", bg: COLORS.grayIcon },
          ]}
        />
      )}

      {route === "calling" && (
        <SimpleInfoScreen
          title="Bluetooth Calling"
          onBack={() => setRoute("hub")}
          items={[
            { label: "Call Switch & Alerts", value: "0x0014", icon: "call-outline", bg: COLORS.green },
            { label: "Frequent Contacts", value: "0x001c", icon: "people-outline", bg: COLORS.blue },
            { label: "Emergency SOS", value: "0x001f", icon: "alert-circle-outline", bg: COLORS.red },
          ]}
        />
      )}

      {route === "worldclock" && (
        <WorldClockScreen
          state={worldTime}
          onRefresh={async () => setWorldTime(await creekBle.getWorldTime())}
          onSave={async (items) => {
            await creekBle.setWorldTime(items);
            setWorldTime((prev) => ({ ...prev, items }));
          }}
          onBack={() => setRoute("hub")}
        />
      )}

      {route === "firmware" && (
        <SimpleInfoScreen
          title="Firmware Upgrade"
          onBack={() => setRoute("hub")}
          items={[
            { label: "Current OS", value: WATCH_DEFAULTS.osVersion, icon: "hardware-chip-outline", bg: COLORS.grayIcon },
            { label: "Model ID", value: String(WATCH_DEFAULTS.deviceId), icon: "hardware-chip-outline", bg: COLORS.grayIcon },
            { label: "Cloud Check", value: "Use CLI / TUI", icon: "cloud-outline", bg: COLORS.blue },
          ]}
        />
      )}

      {route === "manual" && (
        <SimpleInfoScreen
          title="Product Manual"
          onBack={() => setRoute("hub")}
          items={[
            { label: "Device", value: WATCH_DEFAULTS.name, icon: "book-outline", bg: COLORS.grayIcon },
            { label: "Serial Number", value: WATCH_DEFAULTS.serial, icon: "barcode-outline", bg: COLORS.grayIcon },
            { label: "Endpoint", value: "isExistInstructions", icon: "cloud-done-outline", bg: COLORS.green },
          ]}
        />
      )}

      {route === "lab" && (
        <LabScreen
          logs={logs}
          simMode={simMode}
          onToggleSim={handleToggleSim}
          onRunRaw={handleRunRaw}
          onClearLogs={() => setLogs([])}
          onBack={() => setRoute("general")}
        />
      )}

      <ConnectModal
        visible={connectOpen}
        connected={connected}
        simMode={simMode}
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

      <CloudAuthModal
        visible={authOpen}
        session={cloudSession}
        dialCount={onlineDials.length}
        onClose={() => setAuthOpen(false)}
        onLogin={handleCloudLogin}
        onLogout={handleCloudLogout}
        onRefreshCatalog={handleRefreshOnlineDials}
      />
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
  root: { flex: 1, backgroundColor: COLORS.bg },
});
