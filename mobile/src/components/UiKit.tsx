import React, { useEffect, useState } from "react";
import {
  Image,
  ScrollView,
  StyleSheet,
  Switch,
  Text,
  TouchableOpacity,
  View,
} from "react-native";
import { Ionicons } from "@expo/vector-icons";
import * as Haptics from "expo-haptics";
import { COLORS, DIAL_PALETTES } from "../theme";

type IoniconName = React.ComponentProps<typeof Ionicons>["name"];

export function SubScreenShell({
  title,
  onBack,
  right,
  children,
}: {
  title: string;
  onBack: () => void;
  right?: React.ReactNode;
  children: React.ReactNode;
}) {
  return (
    <View style={styles.shell}>
      <View style={styles.navBar}>
        <TouchableOpacity
          activeOpacity={0.7}
          onPress={() => {
            Haptics.selectionAsync().catch(() => {});
            onBack();
          }}
          style={styles.backBtn}
        >
          <Ionicons name="chevron-back" size={24} color={COLORS.ink} />
        </TouchableOpacity>
        <Text style={styles.navTitle} numberOfLines={1}>
          {title}
        </Text>
        <View style={styles.navRight}>{right ?? null}</View>
      </View>
      <ScrollView
        style={styles.shellScroll}
        contentContainerStyle={styles.shellContent}
        showsVerticalScrollIndicator={false}
      >
        {children}
      </ScrollView>
    </View>
  );
}

export function SettingsGroup({
  title,
  footer,
  children,
}: {
  title?: string;
  footer?: string;
  children: React.ReactNode;
}) {
  return (
    <View style={styles.groupWrap}>
      {title ? <Text style={styles.groupTitle}>{title}</Text> : null}
      <View style={styles.groupCard}>{children}</View>
      {footer ? <Text style={styles.groupFooter}>{footer}</Text> : null}
    </View>
  );
}

export function SettingsRow({
  icon,
  iconBg,
  title,
  subtitle,
  rightText,
  showChevron = false,
  switchValue,
  onSwitchChange,
  rightElement,
  onPress,
  isLast = false,
}: {
  icon?: IoniconName;
  iconBg?: string;
  title: string;
  subtitle?: string;
  rightText?: string;
  showChevron?: boolean;
  switchValue?: boolean;
  onSwitchChange?: (val: boolean) => void;
  rightElement?: React.ReactNode;
  onPress?: () => void;
  isLast?: boolean;
}) {
  const inner = (
    <View style={[styles.row, !isLast && styles.rowBorder]}>
      {icon ? (
        <View style={[styles.iconBadge, { backgroundColor: iconBg ?? COLORS.grayIcon }]}>
          <Ionicons name={icon} size={17} color="#FFFFFF" />
        </View>
      ) : null}
      <View style={styles.rowText}>
        <Text style={styles.rowTitle} numberOfLines={1}>
          {title}
        </Text>
        {subtitle ? (
          <Text style={styles.rowSub} numberOfLines={1}>
            {subtitle}
          </Text>
        ) : null}
      </View>
      {rightText ? (
        <Text style={styles.rightText} numberOfLines={1}>
          {rightText}
        </Text>
      ) : null}
      {rightElement ?? null}
      {typeof switchValue === "boolean" && onSwitchChange ? (
        <Switch
          value={switchValue}
          onValueChange={(v) => {
            Haptics.selectionAsync().catch(() => {});
            onSwitchChange(v);
          }}
          trackColor={{ false: "#2A2E38", true: COLORS.green }}
          thumbColor="#FFFFFF"
        />
      ) : null}
      {showChevron ? (
        <Ionicons
          name="chevron-forward"
          size={18}
          color={COLORS.inkMuted}
          style={styles.chevron}
        />
      ) : null}
    </View>
  );

  if (onPress) {
    return (
      <TouchableOpacity
        activeOpacity={0.65}
        onPress={() => {
          Haptics.selectionAsync().catch(() => {});
          onPress();
        }}
      >
        {inner}
      </TouchableOpacity>
    );
  }
  return inner;
}

/**
 * Realistic circular watch face preview thumbnails inspired by real Btalk 3 GPS dials.
 */
export function WatchFaceThumb({
  name,
  previewUrl,
  size = 86,
  active = false,
  onPress,
}: {
  name: string;
  previewUrl?: string;
  size?: number;
  active?: boolean;
  onPress?: () => void;
}) {
  const [imgFailed, setImgFailed] = useState(false);

  useEffect(() => {
    setImgFailed(false);
  }, [previewUrl]);

  const meta = DIAL_PALETTES[name] ?? {
    label: name.replace(".bin", ""),
    accent: "#22C55E",
    secondary: "#1C1F26",
    style: "minimal" as const,
  };
  const r = size / 2;
  const innerSize = size - 4;

  const face = (
    <View
      style={[
        styles.thumbOuter,
        {
          width: size,
          height: size,
          borderRadius: r,
          borderColor: active ? COLORS.green : "rgba(255,255,255,0.12)",
          borderWidth: active ? 2 : 1.5,
          backgroundColor: "#050608",
        },
      ]}
    >
      {previewUrl && !imgFailed ? (
        <Image
          source={{ uri: previewUrl }}
          onError={() => setImgFailed(true)}
          style={{
            width: innerSize,
            height: innerSize,
            borderRadius: innerSize / 2,
          }}
          resizeMode="cover"
        />
      ) : (
        <>
          {meta.style === "bold" && (
        <View style={styles.thumbCenter}>
          <Text
            style={{
              color: meta.accent,
              fontSize: size * 0.37,
              fontWeight: "900",
              lineHeight: size * 0.34,
              letterSpacing: -1.5,
            }}
          >
            10
          </Text>
          <Text
            style={{
              color: meta.accent,
              fontSize: size * 0.37,
              fontWeight: "900",
              lineHeight: size * 0.34,
              letterSpacing: -1.5,
            }}
          >
            08
          </Text>
        </View>
      )}

      {meta.style === "chrono" && (
        <View style={styles.thumbCenter}>
          <View
            style={[
              styles.chronoSub,
              {
                width: size * 0.28,
                height: size * 0.28,
                borderRadius: size * 0.14,
                top: size * 0.14,
              },
            ]}
          />
          <View
            style={[
              styles.chronoSub,
              {
                width: size * 0.28,
                height: size * 0.28,
                borderRadius: size * 0.14,
                left: size * 0.11,
                top: size * 0.39,
              },
            ]}
          />
          <View
            style={[
              styles.chronoSub,
              {
                width: size * 0.28,
                height: size * 0.28,
                borderRadius: size * 0.14,
                right: size * 0.11,
                top: size * 0.39,
              },
            ]}
          />
          <View
            style={{
              position: "absolute",
              width: size * 0.03,
              height: size * 0.28,
              backgroundColor: "#E5E7EB",
              borderRadius: 2,
              transform: [{ rotate: "-32deg" }, { translateY: -size * 0.1 }],
            }}
          />
          <View
            style={{
              position: "absolute",
              width: size * 0.025,
              height: size * 0.34,
              backgroundColor: meta.accent,
              borderRadius: 2,
              transform: [{ rotate: "46deg" }, { translateY: -size * 0.12 }],
            }}
          />
          <View
            style={{
              width: size * 0.08,
              height: size * 0.08,
              borderRadius: size * 0.04,
              backgroundColor: meta.accent,
            }}
          />
        </View>
      )}

      {meta.style === "purple" && (
        <View style={styles.thumbCenter}>
          <Text
            style={{
              color: "#C4B5FD",
              fontSize: size * 0.25,
              fontWeight: "700",
              letterSpacing: -0.5,
            }}
          >
            10<Text style={{ color: "#7C3AED" }}>08</Text>
          </Text>
          <View
            style={{
              width: size * 0.62,
              height: size * 0.13,
              borderRadius: 6,
              backgroundColor: "rgba(139,92,246,0.22)",
              marginTop: 4,
              justifyContent: "center",
              paddingHorizontal: 4,
            }}
          >
            <View
              style={{
                width: "68%",
                height: 3,
                borderRadius: 2,
                backgroundColor: "#A855F7",
              }}
            />
          </View>
          <View style={{ flexDirection: "row", gap: 4, marginTop: 6 }}>
            <View style={{ width: size * 0.14, height: size * 0.14, borderRadius: 99, backgroundColor: "rgba(168,85,247,0.35)" }} />
            <View style={{ width: size * 0.14, height: size * 0.14, borderRadius: 99, backgroundColor: "rgba(168,85,247,0.25)" }} />
            <View style={{ width: size * 0.14, height: size * 0.14, borderRadius: 99, backgroundColor: "rgba(168,85,247,0.35)" }} />
          </View>
        </View>
      )}

      {meta.style === "minimal" && (
        <View style={styles.thumbCenter}>
          <Text style={{ color: COLORS.inkSecondary, fontSize: size * 0.085, fontWeight: "700" }}>
            TUE 02
          </Text>
          <Text
            style={{
              color: meta.accent,
              fontSize: size * 0.26,
              fontWeight: "800",
              lineHeight: size * 0.26,
            }}
          >
            10
          </Text>
          <Text
            style={{
              color: `${meta.accent}B0`,
              fontSize: size * 0.26,
              fontWeight: "800",
              lineHeight: size * 0.24,
            }}
          >
            08
          </Text>
          <View style={{ flexDirection: "row", gap: 2, marginTop: 4 }}>
            {[0, 1, 2, 3, 4].map((i) => (
              <View
                key={i}
                style={{
                  width: 3,
                  height: 4,
                  borderRadius: 1,
                  backgroundColor: i < 4 ? meta.accent : "#333",
                }}
              />
            ))}
          </View>
        </View>
      )}

      {meta.style === "ring" && (
        <View style={styles.thumbCenter}>
          <View
            style={{
              width: size * 0.78,
              height: size * 0.78,
              borderRadius: size * 0.39,
              borderWidth: 2,
              borderColor: `${meta.accent}55`,
              alignItems: "center",
              justifyContent: "center",
            }}
          >
            <View style={{ flexDirection: "row", alignItems: "center", gap: 5 }}>
              <View>
                <Text style={{ color: "#FFFFFF", fontSize: size * 0.22, fontWeight: "900", lineHeight: size * 0.22 }}>
                  10
                </Text>
                <Text style={{ color: meta.accent, fontSize: size * 0.22, fontWeight: "900", lineHeight: size * 0.22 }}>
                  08
                </Text>
              </View>
              <View
                style={{
                  width: size * 0.24,
                  height: size * 0.24,
                  borderRadius: size * 0.12,
                  borderWidth: 2.5,
                  borderColor: meta.accent,
                }}
              />
            </View>
          </View>
        </View>
      )}
        </>
      )}
    </View>
  );

  if (onPress) {
    return (
      <TouchableOpacity
        activeOpacity={0.78}
        onPress={() => {
          Haptics.selectionAsync().catch(() => {});
          onPress();
        }}
      >
        {face}
      </TouchableOpacity>
    );
  }
  return face;
}

const styles = StyleSheet.create({
  shell: { flex: 1, backgroundColor: COLORS.bg },
  navBar: {
    flexDirection: "row",
    alignItems: "center",
    justifyContent: "space-between",
    paddingHorizontal: 10,
    paddingVertical: 10,
  },
  backBtn: {
    width: 40,
    height: 40,
    borderRadius: 20,
    alignItems: "center",
    justifyContent: "center",
  },
  navTitle: {
    color: COLORS.ink,
    fontSize: 17,
    fontWeight: "600",
    flex: 1,
    textAlign: "center",
  },
  navRight: {
    minWidth: 40,
    alignItems: "flex-end",
    paddingRight: 6,
  },
  shellScroll: { flex: 1 },
  shellContent: { paddingHorizontal: 16, paddingBottom: 40, paddingTop: 4 },
  groupWrap: { marginBottom: 16 },
  groupTitle: {
    color: COLORS.inkSecondary,
    fontSize: 13,
    fontWeight: "500",
    marginBottom: 8,
    marginLeft: 14,
  },
  groupFooter: {
    color: COLORS.inkMuted,
    fontSize: 12,
    lineHeight: 17,
    marginTop: 8,
    marginHorizontal: 14,
  },
  groupCard: {
    backgroundColor: COLORS.card,
    borderRadius: 18,
    overflow: "hidden",
  },
  row: {
    flexDirection: "row",
    alignItems: "center",
    paddingVertical: 13,
    paddingHorizontal: 14,
    minHeight: 54,
  },
  rowBorder: {
    borderBottomWidth: StyleSheet.hairlineWidth,
    borderBottomColor: COLORS.hairline,
  },
  iconBadge: {
    width: 30,
    height: 30,
    borderRadius: 15,
    alignItems: "center",
    justifyContent: "center",
    marginRight: 13,
  },
  rowText: { flex: 1, marginRight: 8 },
  rowTitle: { color: COLORS.ink, fontSize: 15, fontWeight: "500" },
  rowSub: { color: COLORS.inkMuted, fontSize: 12, marginTop: 2 },
  rightText: { color: COLORS.inkSecondary, fontSize: 14, marginRight: 4 },
  chevron: { marginLeft: 2 },
  thumbOuter: { overflow: "hidden", alignItems: "center", justifyContent: "center" },
  thumbCenter: {
    width: "100%",
    height: "100%",
    alignItems: "center",
    justifyContent: "center",
  },
  chronoSub: {
    position: "absolute",
    backgroundColor: "rgba(180,190,205,0.22)",
    borderWidth: 1,
    borderColor: "rgba(255,255,255,0.25)",
  },
});
