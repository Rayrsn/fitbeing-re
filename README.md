# FitBeing / Btalk 3 GPS Reverse Engineering Notes

Research notes and read-only tooling documenting the **FitBeing 2.8.15** (`com.watchic.app`, Creek Wearable / Flutter platform) companion app protocol for the **Zeblaze Btalk 3 GPS** (`leopard`, Actions Semiconductor `10D6:B009`, GNSS `UC6228CI`).

> Raw APKs, decompiled trees, and live phone captures are intentionally excluded via `.gitignore`.

## Documentation Index

| Document | Contents |
|----------|----------|
| [notes/findings.md](notes/findings.md) | Initial APK inventory, framework markers, and investigation checklist |
| [notes/protocol_architecture.md](notes/protocol_architecture.md) | Dart 3.9.2 AOT snapshot details, 159 `creek_blue_manage` modules, 82 `.pb.dart` + 4 `.pbenum.dart` protobuf modules, 179 cloud network files |
| [notes/native_libs_and_channels.md](notes/native_libs_and_channels.md) | Roles and exports of Creek native `.so` libraries (incl. `libcreekActRes.so`, `libcreek_gnss_algorithm.so`, `libgojni.so`) and all Android `MethodChannel` / `EventChannel` bridges |
| [notes/watch_endpoints.md](notes/watch_endpoints.md) | Live `Btalk 3 GPS` BLE GATT table, Classic BT/SPP profiles, all 262 categorized `protocol_*` endpoints, and watch-related Cloud HTTP APIs |
| [notes/wire_protocol.md](notes/wire_protocol.md) | Verified Creek BLE wire framing (`0xC1`/`0xC2`/`0xC3`, `CRC-16/CCITT-FALSE` LE), 19 live `cmd_id`s, `protocol_function_table`, installed watch faces, AGPS format, and screen/wrist-raise schema |
| [notes/cmd_id_table.md](notes/cmd_id_table.md) | Complete **142/143 `CmdId` enum table** extracted from `cmd_id_manager.dart` via `blutter` |

## Mobile App (`LEOPARD // OS`)

Interactive 3D React Native (Expo + TypeScript + `three` / `expo-gl`) Android companion app in [mobile/](mobile/) with real BLE control (`react-native-ble-plx`) and a built-in Sim Mode fallback:

- **STUDIO:** Procedural 3D Btalk 3 GPS watch (drag to orbit, tap for pulse, **EXPLODE** / **WIRE** / **PULSE** modes), live telemetry bento grid, and `SYNC TIME` / `FIND` / `READ` actions.
- **CONTROL:** Horizontal carousel of all 7 installed watch faces (re-themes the 3D watch dynamically and sends `0x0016`), brightness/timeout/wrist-raise/AOD controls (`0x0009`), test notification (`0x0113`), and weather push (`0x0012`).
- **VITALS:** Interactive 3D concentric biometric/goal rings (drag to orbit, tap to pulse), live `0x0003` daily goals (`STEPS`, `CALORIES`, `DISTANCE`, `SLEEP`), Alarm setter (`0x0007`), and Do Not Disturb schedule (`0x0008`).
- **LAB:** Raw Creek BLE frame console with presets, custom hex TX, CRC-16 badges, and decoded protobuf JSON.

```bash
cd mobile
npm install
npx expo run:android   # builds and installs on a connected Android device
```

## Cross-Platform Setup (Linux, macOS, Windows)

Requires Python **3.10+**.

```bash
# Minimal TUI + read-only cloud/protocol tools
pip install -e .

# Recommended: cross-platform BLE (bleak) + cloud login (bcrypt, cryptography)
pip install -e ".[all]"

# Launch the TUI
python -m tui
```

- **BLE transport (`scripts/creek_ble.py`):** Automatically uses **`bleak`** (Windows WinRT, macOS CoreBluetooth, Linux BlueZ) when installed. On **Linux** without `bleak`, it falls back directly to system `dbus` + `gi.repository.GLib` + `bluetoothctl le.connect` with zero extra pip installs. Use `--backend auto|bleak|bluez` to override.
- **Capture parsing (`scripts/parse_creek_btsnoop.py` & `[9] Frames` tab):** Optional; requires `tshark` (Wireshark CLI) in `PATH`.
- **Linux-only helper:** `scripts/btalk_gatt_info.py` uses BlueZ D-Bus directly.

## Interactive TUI

Launch the keyboard-driven **FitBeing / Btalk 3 GPS Explorer** (built with `rich`, reads dynamically from `notes/`):

```bash
python3 -m tui
```

Tabs: `Overview` · `CmdIds` (searchable 142/143 table) · `GATT` · `Cloud` · `Auth` (email/password flow, in-memory session) · `Tools` (run scripts inline, scrollable output with `o`, `y`/`n` confirmation for BLE actions) · `Docs` (Markdown viewer) · `Settings` (region, firmware ID/version, MAC, language, HTTP method, color theme) · `Frames` (interactive `btsnoop` frame & protobuf inspector).  
Themes (`c` to cycle live): `bubblegum` (default) · `catppuccin` · `tokyonight` · `gruvbox`.  
Keys: `1-9` / `Tab` switch tabs · `↑/↓` or `j/k` scroll · `o` focus Tools output · `y/n` confirm BLE · `←/→` cycle setting · `/` search · `c` theme · `t` sign in · `Enter` run/edit · `r` reload · `q` quit.

## Helper Scripts

| Script | Purpose |
|--------|---------|
| [scripts/btalk_gatt_info.py](scripts/btalk_gatt_info.py) | Read-only BlueZ D-Bus GATT inspector for `Btalk 3 GPS` (`F4:4E:FD:A2:F2:6F`) |
| [scripts/parse_creek_btsnoop.py](scripts/parse_creek_btsnoop.py) | Reassembles Creek BLE frames from `btsnoop_hci` captures, verifies RX CRC-16, and summarizes `cmd_id`s |
| [scripts/creek_proto.py](scripts/creek_proto.py) | Pure-Python Creek BLE framing (`0xC1`/`0xC2`/`0xC3`), `0xD1`–`0xD8` file transfer framing, `CRC-16/CCITT-FALSE`, protobuf codec, and setter builders |
| [scripts/creek_ble.py](scripts/creek_ble.py) | Direct BlueZ D-Bus BLE client: getters, setters (`--dry-run`), `health-realtime`, `health-sync`, `listen`, and safe `upload-file` (`--apply` guard) |
| [scripts/check_firmware_update.py](scripts/check_firmware_update.py) | Queries FitBeing/Creek firmware upgrade endpoints (`/service-device/v1/upgrade` and `open.creekcould.com/v1/upgrade`) using the recovered `DeviceUpgradeRequestModel` schema |
| [scripts/cloud_query.py](scripts/cloud_query.py) | Cloud API helper for dials, ephemeris, manuals, user info, timezones, weather search, health data, token refresh, and signed S3 asset downloads |

## Quick Summary

- **Target XAPK:** `Fitbeing_2.8.15.xapk` (196M, SHA-256 `e9002aa9560123f35704ae1d66702b9d1ae1cbe819b69ae09d88ce3fd855d2ab`)
  - `base.apk` (`09fd23f1...`) — 9 DEX files, `assets/flutter_assets/`
  - `split_0.apk` (`2ec3ade7...`) — 54 `arm64-v8a` `.so` libraries
  - `split_1.apk`–`split_3.apk` — resources / splits
- **Watch Identity:** `Btalk 3 GPS`, model `leopard`, BLE hardware ID `4058` (`0x0fda`), cloud model ID `4564058`, screen `466×466`, GNSS `UC6228CI`
- **Primary BLE Service:** `00000ff0-0000-1000-8000-00805f9b34fb`
  - TX (Phone → Watch): `00000001` (`write-without-response`, `write`)
  - RX (Watch → Phone): `00000002` (`notify`, CCCD `00002902`)
- **Other Transports:** Vendor GATT `0000ffd0` (`ffd1`/`ffd2`/`ffd3`) and Classic BT SPP `00001101`
