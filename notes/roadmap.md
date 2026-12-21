# FitBeing vs. TUI — Feature Gap Roadmap

Everything the FitBeing 2.8.15 app supports (verified from `cmd_id_table.md`, `watch_endpoints.md`, `protocol_architecture.md`, and `native_libs_and_channels.md`) that the TUI (`python3 -m tui`) does **not** yet implement.

---

## 1. Direct BLE Watch Control (Service `00000ff0`: TX `00000001` / RX `00000002`)
Right now the TUI only reads standard GATT characteristics via `btalk_gatt_info.py`. It does **not** yet speak the Creek protobuf frame protocol (`0xC1`/`0xC2`/`0xC3` + `CRC-16/CCITT-FALSE` LE) over BLE:

- [ ] **Device & System (`0x0001`–`0x0006`, `0x0018`, `0x0022`, `0x0023`, `0x0035`, `0x0040`, `0x0045`, `0x004c`)**
  - Read full `device_info` (`0x0001`), battery, firmware version, screen size, GNSS ID
  - Sync watch date/time/timezone (`0x0002`)
  - Read/write user profile & daily goals (`0x0003`)
  - Set watch language (`0x0004`), binding/handshake (`0x0005`), system actions (`0x0006`: reboot, factory reset, shutdown)
  - Find My Watch / Find My Phone (`0x0018`)
  - Negotiate BLE MTU (`0x0022`), hotkey/crown mapping (`0x0023`), watch orientation (`0x0035`), volume adjust (`0x0040`), passcode (`0x004c`)
- [ ] **Display, Focus & Reminders (`0x0007`–`0x000d`, `0x0017`, `0x001b`, `0x0025`, `0x002e`, `0x003b`, `0x003e`, `0x0043`, `0x0047`)**
  - Alarms CRUD (`0x0007`)
  - Do Not Disturb / Focus & Sleep modes (`0x0008`, `0x0025`)
  - Screen brightness, `showInterval` duration, night auto-adjust, raise-to-wake, AOD schedule (`0x0009`)
  - Health monitoring toggles (`0x000a`), sleep monitor (`0x000b`), water/hydration reminders (`0x000c`, `0x0030`, `0x0043`), standing reminders (`0x000d`)
  - Schedule/calendar sync (`0x0017`, `0x0037`), world clock cities (`0x001b`), morning greetings (`0x002e`), gestures (`0x003b`), medicine reminders (`0x003e`), prayer times (`0x0047`)
- [ ] **Live Health Sync & Realtime Sensors (`0x000e`, `0x0010`, `0x0021`, `0x0032`, `0x0036`, `0x0038`, `0x003d`, `0x003f`, `0x0044`, `0x010e`)**
  - Query pending health sync counts (`0x000e`) and pull bulk health records (`0x010e`): activity, steps, HR, HRV, SpO2, sleep, stress, noise, respiratory, temperature
  - Listen for unsolicited `EVENT_ID_SYNC_DATA` notifications (`0x0010`)
  - Realtime health streaming (`0x0044`), one-key measure (`0x0036`), health snapshot (`0x0038`), sensor raw data (`0x0021`, `0x0032`), HR broadcast switch (`0x0049`)
- [ ] **Workouts, Sports & GPS (`0x0015`, `0x0027`, `0x003a`, `0x0048`, `0x004a`)**
  - Read supported sports & sort order (`0x0015`), HR zones, auto-recognition, targets, VO2 max, courses, live workout control
  - Upload AGNSS `.agnss` offline ephemeris files (`0x0042` / `fileTran`)
  - Offline map & route management (`0x003a`, `0x0048`, `0x004a`)
- [ ] **Watch Faces, Files & OTA (`0x0016`, `0x0034`, `0x003c`, `0x0042`)**
  - List installed watch faces & free storage (`0x0016`), switch active watch face, delete a dial
  - Upload new watch face `.bin` files (`0x0042` / `fileTran`) and build custom photo/video dials (`libcreekActRes.so` / `libindexconvert.so`)
  - Push OTA firmware updates (`0x003c` / `activeOta`)
  - Transfer fonts (`0x0034`), local music files (`0x0033`), watch logs (`0x0020`)
- [ ] **Notifications, Calls, Contacts & Music (`0x0011`–`0x0014`, `0x001c`, `0x001f`, `0x0113`)**
  - Forward push notifications (`0x0113`), configure per-app notification switches & quick replies (`0x0013`)
  - Call reminders & call control (`0x0014`), frequent/SOS contacts (`0x001c`, `0x001f`)
  - Music playback control (`0x0011`), weather push (`0x0012`)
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
- [ ] **TUI UX / Tooling Improvements**
  - Download & verify `.agnss` / watch face `.zip` files directly from signed S3 URLs
  - Live `adb logcat` / `btsnoop` capture launcher inside the TUI
  - Searchable/interactive protobuf payload inspector for captured `btsnoop` frames
  - Token refresh & auto-save of optional `domainLarge` / `countryCode` in session state
  - Interactive editing of watch face / firmware check responses when an update *is* available
