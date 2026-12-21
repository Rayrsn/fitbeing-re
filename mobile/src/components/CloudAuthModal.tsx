import React, { useState } from "react";
import {
  ActivityIndicator,
  Modal,
  StyleSheet,
  Switch,
  Text,
  TextInput,
  TouchableOpacity,
  View,
} from "react-native";
import { Ionicons } from "@expo/vector-icons";
import * as Haptics from "expo-haptics";
import { CloudSession } from "../cloud/fitbeingCloud";
import { COLORS } from "../theme";

interface CloudAuthModalProps {
  visible: boolean;
  session: CloudSession | null;
  dialCount: number;
  onClose: () => void;
  onLogin: (
    email: string,
    password: string,
    remember: boolean
  ) => Promise<{ ok: boolean; message: string }>;
  onLogout: () => void;
  onRefreshCatalog: () => Promise<void>;
}

export function CloudAuthModal({
  visible,
  session,
  dialCount,
  onClose,
  onLogin,
  onLogout,
  onRefreshCatalog,
}: CloudAuthModalProps) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [showPw, setShowPw] = useState(false);
  const [remember, setRemember] = useState(true);
  const [busy, setBusy] = useState(false);
  const [refreshing, setRefreshing] = useState(false);
  const [error, setError] = useState("");

  const tap = (fn: () => void) => {
    Haptics.selectionAsync().catch(() => {});
    fn();
  };

  const handleSubmit = async () => {
    setBusy(true);
    setError("");
    const res = await onLogin(email, password, remember);
    setBusy(false);
    if (!res.ok) {
      setError(res.message);
    } else {
      setPassword("");
      onClose();
    }
  };

  const handleRefresh = async () => {
    setRefreshing(true);
    try {
      await onRefreshCatalog();
    } finally {
      setRefreshing(false);
    }
  };

  return (
    <Modal visible={visible} transparent animationType="slide" onRequestClose={onClose}>
      <View style={styles.backdrop}>
        <TouchableOpacity style={styles.scrim} activeOpacity={1} onPress={onClose} />
        <View style={styles.sheet}>
          <View style={styles.handle} />

          <View style={styles.header}>
            <Text style={styles.title}>FitBeing Cloud</Text>
            <TouchableOpacity onPress={() => tap(onClose)} style={styles.closeBtn}>
              <Ionicons name="close" size={18} color={COLORS.inkSecondary} />
            </TouchableOpacity>
          </View>

          {session ? (
            <>
              <View style={styles.accountCard}>
                <View style={styles.accountIcon}>
                  <Ionicons name="checkmark-circle" size={26} color={COLORS.green} />
                </View>
                <View style={{ flex: 1 }}>
                  <Text style={styles.accountEmail} numberOfLines={1}>
                    {session.email}
                  </Text>
                  <Text style={styles.accountMeta}>
                    Region: {session.countryCode ?? "global"} · {dialCount} watch faces ready
                  </Text>
                </View>
              </View>

              <TouchableOpacity
                activeOpacity={0.85}
                disabled={refreshing}
                onPress={() => tap(handleRefresh)}
                style={styles.secondaryBtn}
              >
                {refreshing ? (
                  <ActivityIndicator size="small" color={COLORS.ink} />
                ) : (
                  <Ionicons name="refresh-outline" size={18} color={COLORS.ink} />
                )}
                <Text style={styles.secondaryText}>Refresh Watch Face Catalog</Text>
              </TouchableOpacity>

              <TouchableOpacity
                activeOpacity={0.85}
                onPress={() =>
                  tap(() => {
                    onLogout();
                    onClose();
                  })
                }
                style={[styles.secondaryBtn, styles.logoutBtn]}
              >
                <Ionicons name="log-out-outline" size={18} color={COLORS.red} />
                <Text style={[styles.secondaryText, { color: COLORS.red }]}>
                  Sign Out &amp; Forget Credentials
                </Text>
              </TouchableOpacity>
            </>
          ) : (
            <>
              <View style={styles.heroIcon}>
                <Ionicons name="cloud-outline" size={28} color={COLORS.ink} />
              </View>
              <Text style={styles.subtitle}>
                Sign in to access the official Btalk 3 GPS watch face store. Saved credentials are encrypted in Android Keystore.
              </Text>

              <View style={styles.inputWrap}>
                <Ionicons name="mail-outline" size={18} color={COLORS.inkMuted} />
                <TextInput
                  value={email}
                  onChangeText={setEmail}
                  placeholder="Email address"
                  placeholderTextColor={COLORS.inkMuted}
                  autoCapitalize="none"
                  keyboardType="email-address"
                  style={styles.input}
                />
              </View>

              <View style={styles.inputWrap}>
                <Ionicons name="lock-closed-outline" size={18} color={COLORS.inkMuted} />
                <TextInput
                  value={password}
                  onChangeText={setPassword}
                  placeholder="Password"
                  placeholderTextColor={COLORS.inkMuted}
                  secureTextEntry={!showPw}
                  style={styles.input}
                />
                <TouchableOpacity onPress={() => setShowPw((v) => !v)} hitSlop={8}>
                  <Ionicons
                    name={showPw ? "eye-off-outline" : "eye-outline"}
                    size={18}
                    color={COLORS.inkMuted}
                  />
                </TouchableOpacity>
              </View>

              <View style={styles.rememberRow}>
                <View style={styles.rememberLabelWrap}>
                  <Ionicons name="key-outline" size={16} color={COLORS.inkSecondary} />
                  <Text style={styles.rememberText}>Remember credentials</Text>
                </View>
                <Switch
                  value={remember}
                  onValueChange={setRemember}
                  trackColor={{ false: "rgba(255,255,255,0.12)", true: COLORS.green }}
                  thumbColor="#FFFFFF"
                />
              </View>

              {error ? <Text style={styles.errorText}>{error}</Text> : null}

              <TouchableOpacity
                activeOpacity={0.85}
                disabled={busy}
                onPress={handleSubmit}
                style={[styles.primaryBtn, busy && { opacity: 0.65 }]}
              >
                {busy ? (
                  <ActivityIndicator color="#090A0C" />
                ) : (
                  <>
                    <Ionicons name="log-in-outline" size={18} color="#090A0C" />
                    <Text style={styles.primaryText}>Sign In</Text>
                  </>
                )}
              </TouchableOpacity>
            </>
          )}
        </View>
      </View>
    </Modal>
  );
}

const styles = StyleSheet.create({
  backdrop: {
    flex: 1,
    justifyContent: "flex-end",
    backgroundColor: "rgba(0,0,0,0.68)",
  },
  scrim: { flex: 1 },
  sheet: {
    backgroundColor: COLORS.card,
    borderTopLeftRadius: 28,
    borderTopRightRadius: 28,
    paddingHorizontal: 20,
    paddingTop: 10,
    paddingBottom: 34,
    borderTopWidth: 1,
    borderColor: "rgba(255,255,255,0.08)",
  },
  handle: {
    width: 38,
    height: 4,
    borderRadius: 2,
    backgroundColor: "rgba(255,255,255,0.18)",
    alignSelf: "center",
    marginBottom: 14,
  },
  header: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    marginBottom: 14,
  },
  title: { color: COLORS.ink, fontSize: 18, fontWeight: "700" },
  closeBtn: {
    width: 32,
    height: 32,
    borderRadius: 16,
    backgroundColor: "rgba(255,255,255,0.08)",
    alignItems: "center",
    justifyContent: "center",
  },
  heroIcon: {
    width: 56,
    height: 56,
    borderRadius: 28,
    backgroundColor: "rgba(255,255,255,0.07)",
    alignItems: "center",
    justifyContent: "center",
    alignSelf: "center",
    marginBottom: 12,
  },
  subtitle: {
    color: COLORS.inkSecondary,
    fontSize: 13,
    lineHeight: 19,
    textAlign: "center",
    marginBottom: 18,
  },
  inputWrap: {
    flexDirection: "row",
    alignItems: "center",
    gap: 10,
    backgroundColor: "rgba(255,255,255,0.06)",
    borderRadius: 14,
    paddingHorizontal: 14,
    marginBottom: 10,
  },
  input: {
    flex: 1,
    color: COLORS.ink,
    fontSize: 14,
    paddingVertical: 13,
  },
  rememberRow: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    paddingVertical: 8,
    paddingHorizontal: 4,
    marginBottom: 10,
  },
  rememberLabelWrap: {
    flexDirection: "row",
    alignItems: "center",
    gap: 8,
  },
  rememberText: {
    color: COLORS.inkSecondary,
    fontSize: 13,
    fontWeight: "500",
  },
  errorText: {
    color: COLORS.red,
    fontSize: 12,
    textAlign: "center",
    marginBottom: 10,
  },
  primaryBtn: {
    backgroundColor: "#F5F7FA",
    borderRadius: 999,
    paddingVertical: 15,
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "center",
    gap: 8,
    marginTop: 4,
  },
  primaryText: {
    color: "#090A0C",
    fontSize: 15,
    fontWeight: "600",
  },
  accountCard: {
    flexDirection: "row",
    alignItems: "center",
    gap: 12,
    backgroundColor: "rgba(255,255,255,0.06)",
    borderRadius: 16,
    padding: 14,
    marginBottom: 14,
  },
  accountIcon: {
    width: 42,
    height: 42,
    borderRadius: 21,
    backgroundColor: "rgba(34,197,94,0.12)",
    alignItems: "center",
    justifyContent: "center",
  },
  accountEmail: {
    color: COLORS.ink,
    fontSize: 15,
    fontWeight: "600",
    marginBottom: 2,
  },
  accountMeta: {
    color: COLORS.inkSecondary,
    fontSize: 12,
  },
  secondaryBtn: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "center",
    gap: 8,
    backgroundColor: "rgba(255,255,255,0.08)",
    borderRadius: 999,
    paddingVertical: 14,
    marginBottom: 10,
  },
  logoutBtn: {
    backgroundColor: "rgba(239,68,68,0.12)",
  },
  secondaryText: {
    color: COLORS.ink,
    fontSize: 14,
    fontWeight: "600",
  },
});
