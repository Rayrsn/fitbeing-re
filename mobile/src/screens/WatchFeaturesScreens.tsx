import React, { useEffect, useState } from "react";
import {
  Alert,
  StyleSheet,
  Text,
  TextInput,
  TouchableOpacity,
  View,
} from "react-native";
import { Ionicons } from "@expo/vector-icons";
import * as Haptics from "expo-haptics";
import { SettingsGroup, SettingsRow, SubScreenShell } from "../components/UiKit";
import {
  ButtonCrownState,
  CROWN_LONG_PRESS_OPTIONS,
  ContactItem,
  ContactsState,
  MenstruationState,
  QUICK_CARD_NAMES,
  QuickCardsState,
  StandingRemindState,
  WATCH_LANGUAGES,
  WorldTimeItem,
  WorldTimeState,
} from "../protocol/creekProto";
import { COLORS } from "../theme";

function formatOffset(offsetMin: number): string {
  const sign = offsetMin >= 0 ? "+" : "-";
  const abs = Math.abs(offsetMin);
  const h = Math.floor(abs / 60);
  const m = abs % 60;
  return m === 0 ? `UTC${sign}${h}` : `UTC${sign}${h}:${String(m).padStart(2, "0")}`;
}

function pad2(n: number): string {
  return String(Math.max(0, Math.floor(n))).padStart(2, "0");
}

// ── 1. Quick Cards / Swipe Widgets (0x001a) ──────────────────────────────────

export function QuickCardsScreen({
  state,
  onRefresh,
  onSave,
  onBack,
}: {
  state: QuickCardsState;
  onRefresh: () => Promise<void>;
  onSave: (cards: number[]) => Promise<void>;
  onBack: () => void;
}) {
  const [cards, setCards] = useState<number[]>(state.cards);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setCards(state.cards);
  }, [state.cards]);

  const move = (idx: number, dir: -1 | 1) => {
    const nextIdx = idx + dir;
    if (nextIdx < 0 || nextIdx >= cards.length) return;
    const copy = [...cards];
    [copy[idx], copy[nextIdx]] = [copy[nextIdx], copy[idx]];
    setCards(copy);
  };

  const remove = (idx: number) => {
    if (cards.length <= state.min) {
      Alert.alert("Minimum reached", `Watch requires at least ${state.min} quick card(s).`);
      return;
    }
    setCards(cards.filter((_, i) => i !== idx));
  };

  const add = (id: number) => {
    if (cards.length >= state.max) {
      Alert.alert("Maximum reached", `Watch supports up to ${state.max} quick cards.`);
      return;
    }
    if (!cards.includes(id)) setCards([...cards, id]);
  };

  const poolIds = state.supportedCards?.length
    ? state.supportedCards
    : Object.keys(QUICK_CARD_NAMES).map(Number);
  const availableIds = poolIds.filter((id) => !cards.includes(id));

  const save = async () => {
    setSaving(true);
    try {
      await onSave(cards);
      await onRefresh();
      Haptics.notificationAsync(Haptics.NotificationFeedbackType.Success).catch(() => {});
      Alert.alert("Saved", "Quick cards updated and verified from watch (0x001a).");
    } catch (e) {
      Alert.alert("Failed", e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <SubScreenShell title="Quick Cards" onBack={onBack}>
      <SettingsGroup
        title={`Active Swipe Cards (${cards.length}/${state.max})`}
        footer={
          state.statusCode
            ? `Watch returned status code ${state.statusCode} on 0x001a inquire.`
            : "Uses packed enum encoding (0x001a) verified from card.pb.dart."
        }
      >
        {cards.map((id, idx) => (
          <SettingsRow
            key={`${id}-${idx}`}
            icon="layers-outline"
            iconBg={COLORS.blue}
            title={QUICK_CARD_NAMES[id] ?? `Card #${id}`}
            subtitle={`Type ID ${id}`}
            isLast={idx === cards.length - 1}
            rightElement={
              <View style={styles.rowActions}>
                <TouchableOpacity onPress={() => move(idx, -1)} disabled={idx === 0} hitSlop={6}>
                  <Ionicons name="arrow-up" size={18} color={idx === 0 ? COLORS.inkMuted : COLORS.ink} />
                </TouchableOpacity>
                <TouchableOpacity
                  onPress={() => move(idx, 1)}
                  disabled={idx === cards.length - 1}
                  hitSlop={6}
                >
                  <Ionicons
                    name="arrow-down"
                    size={18}
                    color={idx === cards.length - 1 ? COLORS.inkMuted : COLORS.ink}
                  />
                </TouchableOpacity>
                {state.lockedCards?.includes(id) ? (
                  <Ionicons name="lock-closed-outline" size={18} color={COLORS.inkMuted} />
                ) : (
                  <TouchableOpacity onPress={() => remove(idx)} hitSlop={6}>
                    <Ionicons name="remove-circle-outline" size={20} color={COLORS.red} />
                  </TouchableOpacity>
                )}
              </View>
            }
          />
        ))}
      </SettingsGroup>

      <View style={styles.btnRow}>
        <TouchableOpacity style={styles.secondaryBtn} onPress={() => void onRefresh()}>
          <Ionicons name="refresh" size={16} color={COLORS.ink} />
          <Text style={styles.secondaryBtnText}>Refresh</Text>
        </TouchableOpacity>
        <TouchableOpacity style={styles.primaryBtn} onPress={() => void save()} disabled={saving}>
          <Ionicons name="checkmark" size={16} color="#090A0C" />
          <Text style={styles.primaryBtnText}>{saving ? "Saving…" : "Save to Watch"}</Text>
        </TouchableOpacity>
      </View>

      <SettingsGroup title="Available Cards (tap to add)">
        {availableIds.map((id, idx) => (
          <SettingsRow
            key={id}
            icon="add-circle-outline"
            iconBg={COLORS.grayIcon}
            title={QUICK_CARD_NAMES[id]}
            subtitle={`Type ID ${id}`}
            isLast={idx === availableIds.length - 1}
            onPress={() => add(id)}
          />
        ))}
      </SettingsGroup>
    </SubScreenShell>
  );
}

// ── 2. Button / Crown Long Press (0x0023) ────────────────────────────────────

export function ButtonCrownScreen({
  state,
  onRefresh,
  onSave,
  onBack,
}: {
  state: ButtonCrownState;
  onRefresh: () => Promise<void>;
  onSave: (next: ButtonCrownState) => Promise<void>;
  onBack: () => void;
}) {
  const [longType, setLongType] = useState(state.longType);
  const [pauseWorkout, setPauseWorkout] = useState(state.pauseWorkout);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setLongType(state.longType);
    setPauseWorkout(state.pauseWorkout);
  }, [state.longType, state.pauseWorkout]);

  const save = async () => {
    setSaving(true);
    try {
      await onSave({ longType, pauseWorkout });
      await onRefresh();
      Haptics.notificationAsync(Haptics.NotificationFeedbackType.Success).catch(() => {});
      Alert.alert("Saved", "Crown / button action saved and verified from watch (0x0023).");
    } catch (e) {
      Alert.alert("Failed", e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <SubScreenShell title="Crown & Button" onBack={onBack}>
      <SettingsGroup
        title="2-Second Long Press Action"
        footer={
          state.statusCode
            ? `Watch returned status code ${state.statusCode} on 0x0023 inquire.`
            : "Hold the side/crown button for 2–3 seconds to trigger. SOS needs a contact under Contacts & SOS → SOS; Alexa requires FitBeing Alexa sign-in."
        }
      >
        {CROWN_LONG_PRESS_OPTIONS.map((opt, idx) => (
          <SettingsRow
            key={opt.id}
            icon="radio-button-on-outline"
            iconBg={longType === opt.id ? COLORS.green : COLORS.grayIcon}
            title={opt.label}
            isLast={idx === CROWN_LONG_PRESS_OPTIONS.length - 1}
            rightElement={
              longType === opt.id ? (
                <Ionicons name="checkmark-circle" size={20} color={COLORS.green} />
              ) : null
            }
            onPress={() => setLongType(opt.id)}
          />
        ))}
      </SettingsGroup>

      <SettingsGroup title="Workout Button Behavior">
        <SettingsRow
          icon="pause-circle-outline"
          iconBg={COLORS.amber}
          title="Press to Pause Workout"
          switchValue={pauseWorkout}
          onSwitchChange={setPauseWorkout}
          isLast
        />
      </SettingsGroup>

      <View style={styles.btnRow}>
        <TouchableOpacity style={styles.secondaryBtn} onPress={() => void onRefresh()}>
          <Ionicons name="refresh" size={16} color={COLORS.ink} />
          <Text style={styles.secondaryBtnText}>Refresh</Text>
        </TouchableOpacity>
        <TouchableOpacity style={styles.primaryBtn} onPress={() => void save()} disabled={saving}>
          <Ionicons name="checkmark" size={16} color="#090A0C" />
          <Text style={styles.primaryBtnText}>{saving ? "Saving…" : "Save to Watch"}</Text>
        </TouchableOpacity>
      </View>
    </SubScreenShell>
  );
}

// ── 3. World Clock (0x001b) ──────────────────────────────────────────────────

const PRESET_CITIES: WorldTimeItem[] = [
  { cityName: "London", offsetMin: 0 },
  { cityName: "Paris", offsetMin: 60 },
  { cityName: "Berlin", offsetMin: 60 },
  { cityName: "Istanbul", offsetMin: 180 },
  { cityName: "Dubai", offsetMin: 240 },
  { cityName: "Tokyo", offsetMin: 540 },
  { cityName: "New York", offsetMin: -300 },
  { cityName: "Los Angeles", offsetMin: -480 },
];

export function WorldClockScreen({
  state,
  onRefresh,
  onSave,
  onBack,
}: {
  state: WorldTimeState;
  onRefresh: () => Promise<void>;
  onSave: (items: WorldTimeItem[]) => Promise<void>;
  onBack: () => void;
}) {
  const [items, setItems] = useState<WorldTimeItem[]>(state.items);
  const [city, setCity] = useState("");
  const [offsetHr, setOffsetHr] = useState("0");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setItems(state.items);
  }, [state.items]);

  const addItem = (item: WorldTimeItem) => {
    if (items.length >= state.max) {
      Alert.alert("Maximum reached", `Watch supports up to ${state.max} world clocks.`);
      return;
    }
    setItems([...items, item]);
  };

  const addCustom = () => {
    const trimmed = city.trim();
    const num = Number(offsetHr);
    if (!trimmed || !Number.isFinite(num)) return;
    addItem({ cityName: trimmed, offsetMin: Math.round(num * 60) });
    setCity("");
  };

  const save = async () => {
    setSaving(true);
    try {
      await onSave(items);
      Haptics.notificationAsync(Haptics.NotificationFeedbackType.Success).catch(() => {});
      Alert.alert("Saved", "World Clock cities synced to watch (0x001b).");
    } catch (e) {
      Alert.alert("Failed", e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <SubScreenShell title="World Clock" onBack={onBack}>
      <SettingsGroup title={`Synced Cities (${items.length}/${state.max})`}>
        {items.length === 0 ? (
          <SettingsRow title="No cities added yet" isLast />
        ) : (
          items.map((it, idx) => (
            <SettingsRow
              key={`${it.cityName}-${idx}`}
              icon="globe-outline"
              iconBg={COLORS.amber}
              title={it.cityName}
              subtitle={formatOffset(it.offsetMin)}
              isLast={idx === items.length - 1}
              rightElement={
                <TouchableOpacity
                  onPress={() => setItems(items.filter((_, i) => i !== idx))}
                  hitSlop={6}
                >
                  <Ionicons name="trash-outline" size={18} color={COLORS.red} />
                </TouchableOpacity>
              }
            />
          ))
        )}
      </SettingsGroup>

      <View style={styles.formCard}>
        <Text style={styles.formLabel}>Add Custom City</Text>
        <View style={styles.inputRow}>
          <TextInput
            value={city}
            onChangeText={setCity}
            placeholder="City name"
            placeholderTextColor={COLORS.inkMuted}
            style={[styles.input, { flex: 2 }]}
          />
          <TextInput
            value={offsetHr}
            onChangeText={setOffsetHr}
            placeholder="UTC ±h"
            keyboardType="numbers-and-punctuation"
            placeholderTextColor={COLORS.inkMuted}
            style={[styles.input, { flex: 1 }]}
          />
          <TouchableOpacity style={styles.addMiniBtn} onPress={addCustom}>
            <Ionicons name="add" size={20} color="#090A0C" />
          </TouchableOpacity>
        </View>
        <View style={styles.chipWrap}>
          {PRESET_CITIES.map((p) => (
            <TouchableOpacity key={p.cityName} style={styles.chip} onPress={() => addItem(p)}>
              <Text style={styles.chipText}>
                {p.cityName} ({formatOffset(p.offsetMin)})
              </Text>
            </TouchableOpacity>
          ))}
        </View>
      </View>

      <View style={styles.btnRow}>
        <TouchableOpacity style={styles.secondaryBtn} onPress={() => void onRefresh()}>
          <Ionicons name="refresh" size={16} color={COLORS.ink} />
          <Text style={styles.secondaryBtnText}>Refresh</Text>
        </TouchableOpacity>
        <TouchableOpacity style={styles.primaryBtn} onPress={() => void save()} disabled={saving}>
          <Ionicons name="checkmark" size={16} color="#090A0C" />
          <Text style={styles.primaryBtnText}>{saving ? "Saving…" : "Save to Watch"}</Text>
        </TouchableOpacity>
      </View>
    </SubScreenShell>
  );
}

// ── 4. Frequent Contacts (0x001c) & Emergency SOS Contacts (0x001f) ──────────

export function ContactsScreen({
  contacts,
  sosContacts,
  onRefresh,
  onSaveContacts,
  onSaveSos,
  onBack,
}: {
  contacts: ContactsState;
  sosContacts: ContactsState;
  onRefresh: () => Promise<void>;
  onSaveContacts: (items: ContactItem[]) => Promise<void>;
  onSaveSos: (items: ContactItem[]) => Promise<void>;
  onBack: () => void;
}) {
  const [tab, setTab] = useState<"frequent" | "sos">("frequent");
  const [freqItems, setFreqItems] = useState<ContactItem[]>(contacts.items);
  const [sosItems, setSosItems] = useState<ContactItem[]>(sosContacts.items);
  const [name, setName] = useState("");
  const [phone, setPhone] = useState("");
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setFreqItems(contacts.items);
  }, [contacts.items]);
  useEffect(() => {
    setSosItems(sosContacts.items);
  }, [sosContacts.items]);

  const activeItems = tab === "frequent" ? freqItems : sosItems;
  const maxCount = tab === "frequent" ? contacts.max : sosContacts.max;
  const setActive = tab === "frequent" ? setFreqItems : setSosItems;

  const add = () => {
    const n = name.trim();
    const p = phone.trim();
    if (!n || !p) return;
    if (activeItems.length >= maxCount) {
      Alert.alert("Limit reached", `Max ${maxCount} contacts supported in this list.`);
      return;
    }
    setActive([...activeItems, { name: n, phone: p }]);
    setName("");
    setPhone("");
  };

  const save = async () => {
    setSaving(true);
    try {
      if (tab === "frequent") {
        await onSaveContacts(freqItems);
        Alert.alert("Saved", "Frequent contacts synced to watch (0x001c).");
      } else {
        await onSaveSos(sosItems);
        Alert.alert("Saved", "SOS emergency contacts synced to watch (0x001f).");
      }
      Haptics.notificationAsync(Haptics.NotificationFeedbackType.Success).catch(() => {});
    } catch (e) {
      Alert.alert("Failed", e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <SubScreenShell title="Contacts & SOS" onBack={onBack}>
      <View style={styles.segment}>
        <TouchableOpacity
          style={[styles.segBtn, tab === "frequent" && styles.segBtnActive]}
          onPress={() => setTab("frequent")}
        >
          <Text style={[styles.segText, tab === "frequent" && styles.segTextActive]}>
            Frequent (0x001c)
          </Text>
        </TouchableOpacity>
        <TouchableOpacity
          style={[styles.segBtn, tab === "sos" && styles.segBtnActive]}
          onPress={() => setTab("sos")}
        >
          <Text style={[styles.segText, tab === "sos" && styles.segTextActive]}>
            SOS (0x001f)
          </Text>
        </TouchableOpacity>
      </View>

      <SettingsGroup title={`${tab === "frequent" ? "Frequent" : "Emergency SOS"} (${activeItems.length}/${maxCount})`}>
        {activeItems.length === 0 ? (
          <SettingsRow title="No contacts added" isLast />
        ) : (
          activeItems.map((c, idx) => (
            <SettingsRow
              key={`${c.phone}-${idx}`}
              icon={tab === "sos" ? "alert-circle-outline" : "person-outline"}
              iconBg={tab === "sos" ? COLORS.red : COLORS.blue}
              title={c.name}
              subtitle={c.phone}
              isLast={idx === activeItems.length - 1}
              rightElement={
                <TouchableOpacity
                  onPress={() => setActive(activeItems.filter((_, i) => i !== idx))}
                  hitSlop={6}
                >
                  <Ionicons name="trash-outline" size={18} color={COLORS.red} />
                </TouchableOpacity>
              }
            />
          ))
        )}
      </SettingsGroup>

      <View style={styles.formCard}>
        <Text style={styles.formLabel}>Add Contact</Text>
        <TextInput
          value={name}
          onChangeText={setName}
          placeholder="Name"
          placeholderTextColor={COLORS.inkMuted}
          style={styles.input}
        />
        <View style={styles.inputRow}>
          <TextInput
            value={phone}
            onChangeText={setPhone}
            placeholder="Phone number"
            keyboardType="phone-pad"
            placeholderTextColor={COLORS.inkMuted}
            style={[styles.input, { flex: 1 }]}
          />
          <TouchableOpacity style={styles.addMiniBtn} onPress={add}>
            <Ionicons name="add" size={20} color="#090A0C" />
          </TouchableOpacity>
        </View>
      </View>

      <View style={styles.btnRow}>
        <TouchableOpacity style={styles.secondaryBtn} onPress={() => void onRefresh()}>
          <Ionicons name="refresh" size={16} color={COLORS.ink} />
          <Text style={styles.secondaryBtnText}>Refresh</Text>
        </TouchableOpacity>
        <TouchableOpacity style={styles.primaryBtn} onPress={() => void save()} disabled={saving}>
          <Ionicons name="checkmark" size={16} color="#090A0C" />
          <Text style={styles.primaryBtnText}>{saving ? "Saving…" : "Save to Watch"}</Text>
        </TouchableOpacity>
      </View>
    </SubScreenShell>
  );
}

// ── 5. Watch Language (0x0004) ───────────────────────────────────────────────

export function LanguageScreen({
  currentLangId,
  onSave,
  onBack,
}: {
  currentLangId: number;
  onSave: (langId: number) => Promise<void>;
  onBack: () => void;
}) {
  const [selected, setSelected] = useState(currentLangId);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setSelected(currentLangId);
  }, [currentLangId]);

  const save = async (langId: number) => {
    setSelected(langId);
    setSaving(true);
    try {
      await onSave(langId);
      Haptics.notificationAsync(Haptics.NotificationFeedbackType.Success).catch(() => {});
      const label = WATCH_LANGUAGES.find((l) => l.id === langId)?.label ?? `#${langId}`;
      Alert.alert("Saved", `Watch language set to ${label} (0x0004).`);
    } catch (e) {
      Alert.alert("Failed", e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <SubScreenShell title="Watch Language" onBack={onBack}>
      <SettingsGroup
        title="System Language (0x0004)"
        footer={saving ? "Sending language change to watch…" : "Tap any language to apply it immediately on the watch."}
      >
        {WATCH_LANGUAGES.map((lang, idx) => (
          <SettingsRow
            key={lang.id}
            icon="language-outline"
            iconBg={selected === lang.id ? COLORS.green : COLORS.grayIcon}
            title={lang.label}
            isLast={idx === WATCH_LANGUAGES.length - 1}
            rightElement={
              selected === lang.id ? (
                <Ionicons name="checkmark-circle" size={20} color={COLORS.green} />
              ) : null
            }
            onPress={() => void save(lang.id)}
          />
        ))}
      </SettingsGroup>
    </SubScreenShell>
  );
}

// ── 6. Reminders: Stand-Up (0x000d) & Menstruation / Cycle (0x000f) ──────────

export function RemindersScreen({
  standing,
  menstruation,
  onRefresh,
  onSaveStanding,
  onSaveMenstruation,
  onBack,
}: {
  standing: StandingRemindState;
  menstruation: MenstruationState;
  onRefresh: () => Promise<void>;
  onSaveStanding: (s: StandingRemindState) => Promise<void>;
  onSaveMenstruation: (m: MenstruationState) => Promise<void>;
  onBack: () => void;
}) {
  const [st, setSt] = useState<StandingRemindState>(standing);
  const [mn, setMn] = useState<MenstruationState>(menstruation);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    setSt(standing);
  }, [standing]);
  useEffect(() => {
    setMn(menstruation);
  }, [menstruation]);

  const saveAll = async () => {
    setSaving(true);
    try {
      await onSaveStanding(st);
      await onSaveMenstruation(mn);
      Haptics.notificationAsync(Haptics.NotificationFeedbackType.Success).catch(() => {});
      Alert.alert("Saved", "Stand-Up (0x000d) & Cycle Tracking (0x000f) synced.");
    } catch (e) {
      Alert.alert("Failed", e instanceof Error ? e.message : String(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <SubScreenShell title="Reminders" onBack={onBack}>
      <SettingsGroup title="Stand-Up Reminder (0x000d)">
        <SettingsRow
          icon="walk-outline"
          iconBg={COLORS.blue}
          title="Enabled"
          subtitle={`${pad2(st.startHour)}:${pad2(st.startMinute)} – ${pad2(st.endHour)}:${pad2(st.endMinute)}`}
          switchValue={st.enabled}
          onSwitchChange={(v) => setSt({ ...st, enabled: v })}
        />
        <SettingsRow
          icon="notifications-outline"
          iconBg={COLORS.cyan}
          title="Notify on Watch"
          switchValue={st.notifyFlag}
          onSwitchChange={(v) => setSt({ ...st, notifyFlag: v })}
          isLast
        />
      </SettingsGroup>

      <SettingsGroup title="Cycle Tracking (0x000f)">
        <SettingsRow
          icon="calendar-outline"
          iconBg="#EC4899"
          title="Enabled"
          subtitle={`Period ${mn.periodLength}d · Cycle ${mn.cycleLength}d`}
          switchValue={mn.enabled}
          onSwitchChange={(v) => setMn({ ...mn, enabled: v })}
        />
        <SettingsRow
          icon="notifications-outline"
          iconBg="#F43F5E"
          title="Period Reminders"
          switchValue={mn.reminderSwitch}
          onSwitchChange={(v) => setMn({ ...mn, reminderSwitch: v })}
          isLast
        />
      </SettingsGroup>

      <View style={styles.btnRow}>
        <TouchableOpacity style={styles.secondaryBtn} onPress={() => void onRefresh()}>
          <Ionicons name="refresh" size={16} color={COLORS.ink} />
          <Text style={styles.secondaryBtnText}>Refresh</Text>
        </TouchableOpacity>
        <TouchableOpacity style={styles.primaryBtn} onPress={() => void saveAll()} disabled={saving}>
          <Ionicons name="checkmark" size={16} color="#090A0C" />
          <Text style={styles.primaryBtnText}>{saving ? "Saving…" : "Save to Watch"}</Text>
        </TouchableOpacity>
      </View>
    </SubScreenShell>
  );
}

const styles = StyleSheet.create({
  rowActions: {
    flexDirection: "row",
    alignItems: "center",
    gap: 12,
  },
  btnRow: {
    flexDirection: "row",
    gap: 10,
    marginBottom: 18,
  },
  primaryBtn: {
    flex: 1,
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "center",
    gap: 6,
    backgroundColor: COLORS.green,
    paddingVertical: 12,
    borderRadius: 12,
  },
  primaryBtnText: {
    color: "#090A0C",
    fontSize: 14,
    fontWeight: "700",
  },
  secondaryBtn: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "center",
    gap: 6,
    backgroundColor: "rgba(255,255,255,0.08)",
    paddingHorizontal: 16,
    paddingVertical: 12,
    borderRadius: 12,
    minWidth: 108,
    flexShrink: 0,
  },
  secondaryBtnText: {
    color: COLORS.ink,
    fontSize: 14,
    fontWeight: "600",
  },
  formCard: {
    backgroundColor: COLORS.card,
    borderRadius: 16,
    padding: 14,
    marginBottom: 16,
    gap: 10,
  },
  formLabel: {
    color: COLORS.inkSecondary,
    fontSize: 12,
    fontWeight: "600",
    textTransform: "uppercase",
    letterSpacing: 0.6,
  },
  inputRow: {
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
  },
  input: {
    backgroundColor: "rgba(255,255,255,0.06)",
    borderRadius: 10,
    paddingHorizontal: 12,
    paddingVertical: 9,
    color: COLORS.ink,
    fontSize: 14,
  },
  addMiniBtn: {
    width: 40,
    height: 40,
    borderRadius: 10,
    backgroundColor: COLORS.green,
    alignItems: "center",
    justifyContent: "center",
  },
  chipWrap: {
    flexDirection: "row",
    flexWrap: "wrap",
    gap: 6,
  },
  chip: {
    backgroundColor: "rgba(255,255,255,0.08)",
    paddingHorizontal: 10,
    paddingVertical: 6,
    borderRadius: 999,
  },
  chipText: {
    color: COLORS.inkSecondary,
    fontSize: 12,
  },
  segment: {
    flexDirection: "row",
    backgroundColor: COLORS.card,
    borderRadius: 12,
    padding: 4,
    marginBottom: 16,
    gap: 4,
  },
  segBtn: {
    flex: 1,
    paddingVertical: 9,
    borderRadius: 9,
    alignItems: "center",
  },
  segBtnActive: {
    backgroundColor: COLORS.ink,
  },
  segText: {
    color: COLORS.inkSecondary,
    fontSize: 13,
    fontWeight: "600",
  },
  segTextActive: {
    color: "#090A0C",
  },
});
