# FitBeing vs. TUI — Feature Gap Roadmap

Everything the FitBeing 2.8.15 app supports (verified from `cmd_id_table.md`, `watch_endpoints.md`, `protocol_architecture.md`, and `native_libs_and_channels.md`) that the TUI (`python3 -m tui`) does **not** yet implement.

---

## 1. Direct BLE Watch Control (Service `00000ff0`: TX `00000001` / RX `00000002`)
Right now the TUI only reads standard GATT characteristics via `btalk_gatt_info.py`. It does **not** yet speak the Creek protobuf frame protocol (`0xC1`/`0xC2`/`0xC3` + `CRC-16/CCITT-FALSE` LE) over BLE:

- [x] **Device & System** — `device-info` (`0x0001`), `sync-time` (`0x0002`), `user-info` (`0x0003`), `find-watch` (`0x0018`, fixed `SET=2`), `mtu` (`0x0022`), `table` (`0x001e`) in `scripts/creek_ble.py` *(remaining: language, binding, reboot/reset, hotkey, orientation, volume, passcode)*
- [x] **Display, Focus & Alarms** — `screen`/`set-screen` (`0x0009`), `alarms`/`set-alarm` (`0x0007`), `disturb`/`set-disturb` (`0x0008`) with `--dry-run` *(remaining: monitor, sleep/water/standing, calendar, world clock, medicine, prayer)*
- [x] **Live Health Sync & Realtime Sensors** — `health-sizes` (`0x000e`), `health-realtime` (`0x0044`), `health-sync` (`0x010e`), and `listen` (`0x0010`/`0x001d`/`0x0044` JSONL stream) in `scripts/creek_ble.py`
- [x] **Watch Faces, Files & Notifications** — `dials`/`set-dial`/`delete-dial` (`0x0016`), `push-weather` (`0x0012`), `push-notify` (`0x0113`), and `0xD1`–`0xD8` file transfer framing (`upload-file` with `--dry-run` / `--apply` guard for `.agnss` / `.bin`) *(remaining: live transfer verification, OTA `0x003c`, fonts/music/logs)*
- [ ] **Cards, QR, NFC & Voice/AI (`0x0019`, `0x001a`, `0x0028`, `0x002a`, `0x002b`, `0x002d`, `0x0041`, `0x0050`)**
  - Quick cards (`0x001a`), QR code list (`0x0041`), NFC cards (`0x0050`), mini-programs (`0x0028`)
  - Alexa (`0x0019`), voice assistant & translation (`0x002a`), skills (`0x002b`), Alipay (`0x002d`)

---

## 2. Cloud API Features Not Yet Wired in TUI
Currently wired: `login`, `upgrade`, `dial/listFirmware`, `ephemeris/offLineTime`, `isExistInstructions`, `user/info`, `timezone/pages`.

- [ ] **Health Data Cloud Sync & History (`/service-health-data/v1/...`)**
  - Fetch/upload `activity`, `heart-rate`, `heart-rate-variability`, `sleep`, `spo/second`, `pressure`, `noise`, `respiratory`, `temperatureInfo`, `trainingLoad`, `cardioFitness`, `goal`, `healthSnap`, `sport`, `sportPlan`
- [ ] **Watch Face Store & Downloads (`/service-parts/v1/dial/...`)**
  - Browse categories (`classify/pb/list`), check updates (`classify/isUpdate`), paginated browsing (`pages`), download `.zip` dial packages, inspect `profile`
- [ ] **Device Management & Weather (`/service-device/v1/...`, `/v2/...`)**
  - Bind/unpin device (`device/bind`, `device/bluetooth`), upgrade reporting (`reportedDeviceUpgrade`), `model/color`, `config/updateTime`
  - Weather search & geocoding (`weather/location/search`, `weather/geocode/geo-`, `weather/weatherCollect`)
  - Real-time AGNSS ephemeris (`v2/ephemeris/realTime`) & online music library (`online/music/classify`)
  - Medals (`medal/all`, `medal/record`), sport prescriptions, AI chat/analysis (`/v1/chat/*`)
- [ ] **Routes, Offline Maps & Third-Party Integrations**
  - Offline maps (`/service-user/v1/offlineMap/*`), GPX routes (`/service-user/v1/route/*`)
  - Strava (`strava.com/api/v3`), TrainingPeaks, Google Health Connect, Alexa OAuth
- [ ] **Account & Social Features (`/service-user/v1..v4/...`)**
  - Token refresh (`/v1/auth/token/refresh`), profile editing, password change, logout/delete account
  - Courses, training plans, teams, leaderboards, activity challenges, community feed/posts (`dynamic/*`), feedback/support chat
- [x] **Cloud API & Asset Download Helpers (`scripts/cloud_query.py`)**
  - `dial-classify`, `dial-classify-update`, `dial-pages`, `ephemeris-realtime`, `config-update-time`, `model-color`, `weather-search`, `health-activity`, `health-hr`, `health-hrv`, `health-sleep`, `health-spo2`, `health-sport`, `health-goal`, `token-refresh`, and `download` (signed S3 `.agnss`/`.zip` with SHA-256)
- [x] **TUI UX / Tooling Polish**
  - Scrollable `[6] Tools` output pane (`o` focus toggle + `j`/`k`/`PgUp`/`PgDn` + line indicator)
  - Inline `y`/`n` confirmation prompt before `requires_confirm` BLE actions
  - Interactive `[9] Frames` `btsnoop` frame & protobuf payload viewer tab (reuses `creek_proto.FrameReassembler` + `pb_pretty`)
