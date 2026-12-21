# FitBeing 2.8.15 — Watch Endpoints Map

Target: `Fitbeing_2.8.15.xapk` (`com.watchic.app`, Creek Wearable / Flutter platform, `arm64-v8a`).  
Intended context: interoperability reference for Zeblaze BTalk 3 GPS.

> **Note:** No BTalk 3 GPS / Zeblaze-specific strings appear in `libapp.so`; FitBeing uses the shared **Creek Wearable** protocol across supported watches (selecting supported features dynamically via `protocol_function_table` / `protocol_app_function_table`).

---

## 1. Transport Layer (Live Watch Scan + APK Findings)

### Live Device Identity (`Btalk 3 GPS`)
- **MAC Address:** `F4:4E:FD:A2:F2:6F` (public, dual-mode `BREDR` + `LE`)
- **Model Number (`2a24`):** `leopard`
- **Manufacturer (`2a29`):** `Manufacturer`
- **Battery Level (`2a19`):** `100%` (`0x64`)
- **PnP ID (`2a50`):** `01000000000100`
- **Classic BT Modalias:** `usb:v10D6pB009d0100` (Actions Semiconductor vendor `10D6`)
- **ManufacturerData:** Key `0x0fda` (`4058`), Value `6f f2 a2 fd 4e f4 0d` (first 6 bytes = LE MAC address)

### Live BLE GATT Services & Characteristics (`F4:4E:FD:A2:F2:6F`)
| Service UUID | Characteristic / Descriptor | Flags | Notes |
|--------------|-----------------------------|-------|-------|
| `00001800` (Generic Access) | `00002a00` (Device Name) | `read` | `"Btalk 3 GPS"` |
| | `00002a01` (Appearance) | `read` | |
| | `00002a04` (PPCP) | `read` | |
| `00001801` (Generic Attribute) | `00002a05` (Service Changed) | `indicate` | CCCD `00002902` |
| | `00002b29` (Client Supported Features) | `read`, `write` | |
| | `00002b2a` (Database Hash) | `read` | |
| `0000180f` (Battery Service) | `00002a19` (Battery Level) | `read`, `notify` | `0x64` (100%), CCCD `00002902` |
| `0000180a` (Device Information) | `00002a24` (Model Number) | `read` | `"leopard"` |
| | `00002a29` (Manufacturer Name) | `read` | `"Manufacturer"` |
| | `00002a50` (PnP ID) | `read` | `01000000000100` |
| `0000ffd0` (Vendor / Actions aux) | `0000ffd1` | `write-without-response`, `write` | `ffd0` appears 1× in `libapp.so` |
| | `0000ffd2` | `notify` | CCCD `00002902` |
| | `0000ffd3` | `write-without-response`, `write`, `notify` | CCCD `00002902` |
| **`00000ff0` (Creek Primary)** | **`00000001`** | `write-without-response`, `write` | Exact service match to FitBeing `libapp.so` (phone → watch) |
| | **`00000002`** | `notify` | CCCD `00002902` (watch → phone) |

*(All short UUIDs above are standard Bluetooth Base UUIDs: `0000XXXX-0000-1000-8000-00805f9b34fb`.)*

Service/characteristic discovery in FitBeing runs in Dart (`CreekDeviceServiceDiscovery|deviceToDiscoverServices`, `CreekDeviceDataChannel|characteristicToSetNotifyValue`, `characteristicToWriteValue`, `listenCharacteristicValue`) via `flutter_blue_plus`.

### Live Classic BT (`BREDR`) Profiles (`F4:4E:FD:A2:F2:6F`)
- `00001101` — Serial Port Profile (**SPP**) — matches `sppConnect`/`sppTransfer`/`writeSPP`/`dataSPP` in FitBeing
- `0000110c` — A/V Remote Control Target
- `0000110e` — A/V Remote Control
- `0000111e` — Handsfree (HFP)
- `00001124` — Human Interface Device (HID)
- `00001132` — Message Access Server (MAP)
- `00001200` — PnP Information
- `00000ff0` — Creek custom UUID (also advertised on BR/EDR SDP)

### Native Android MethodChannel (`creek_blue_manage`)
Handled in `com.example.creek_blue_manage.CreekBlueManagePlugin`:
- `endCall`, `registerPhoneState`, `sendSms`
- `getAppLifecycleState`, `getTimeZoneName`
- `isCalendarPermissionGranted`, `isContactPermissionGranted`, `isSmsPermissionGranted`
- `requestCalendarPermissions`, `requestPermission`
- Callback from native → Dart: `onAppLifecycleChanged`

---

## 2. On-Watch Protocol Endpoints (Protobuf)

FitBeing communicates with watches using **82 protobuf modules** (`package:creek_protobuf_plugin/protobuf/*.pb.dart`) and **262 `protocol_*` message symbols** routed via `cmd_id_manager.dart` (`cmdIdToCoding` / `cmdIdToDecoding`).

### Device, Binding & System
- `protocol_bind_operate` / `protocol_bind_reply`
- `protocol_connect_status_inquire_reply` / `protocol_connect_status_operate`
- `protocol_device_info`, `protocol_device_batt_info`, `protocol_bt_name`
- `protocol_device_time_operate`, `protocol_time`
- `protocol_language_inquire_reply` / `protocol_language_operate`
- `protocol_system_operate`
- `protocol_function_table`, `protocol_app_function_table`
- `protocol_perferences`, `protocol_passcode_inquire_reply`
- `protocol_find_phone_watch_inquire_reply` / `protocol_find_phone_watch_operate`
- `protocol_button_crown_inquire_reply` / `protocol_button_crown_operate`
- `protocol_hot_key` (`hotKey.pb.dart`)
- `protocol_watch_direction_inquire_reply` / `protocol_watch_direction_operate`
- `protocol_watch_sensors_inquire_reply` / `protocol_watch_sensors_operate`
- `protocol_motor_preview_inquire_reply` / `protocol_motor_preview_operate`
- `protocol_volume_adjust_inquire_reply`
- `protocol_screen_aod_time_setting`, `protocol_screen_brightness_inquire_reply`, `protocol_screen_brightness_operate`, `protocol_screen_night_auto_adjust`
- `protocol_gesture_control_inquire_reply` / `protocol_gesture_control_operate`
- `protocol_user_info_inquire_reply` / `protocol_user_info_operate`, `protocol_personal_info`, `protocol_goal_setting`
- `protocol_event_report`, `protocol_event_tracking_inquire_reply`, `protocol_event_tracking_operate`
- `protocol_ir_calibration_button_inquire_reply` / `protocol_ir_calibration_button_operate`
- `protocol_whitelist`

### Health, Sleep & Sensors
- `protocol_health_get_data_size_inquire_reply`, `protocol_health_get_data_size_item`, `protocol_health_get_data_size_operate`, `protocol_health_get_data_size_set_reply`
- `protocol_health_sync_head` / `protocol_health_sync_head_reply`
- `protocol_health_monitor_auto_adjust`, `protocol_health_monitor_inquire_reply`, `protocol_health_monitor_operate`
- `protocol_health_realtime_data_operate`, `protocol_health_realtime_inquire_reply`, `protocol_health_realtime_operate`
- `protocol_health_snap_inquire_reply`, `protocol_health_snap_item`
- `protocol_heart_monitor_notify`
- `protocol_hr_broadcast_switch_inquire_reply` / `protocol_hr_broadcast_switch_operate`
- `protocol_blood_pressure_inquire_reply`, `protocol_blood_pressure_item`
- `protocol_onekey_measure_inquire_reply` / `protocol_onekey_measure_operate`
- `protocol_sleep_monitor_inquire_reply` / `protocol_sleep_monitor_operate`
- `protocol_sensor_rawdata_tran_inquire_reply`
- `protocol_cardio_fitness_inquire_reply` / `protocol_cardio_fitness_operate`
- `protocol_menstruation_inquire_reply` / `protocol_menstruation_operate`, `protocol_menstrual_period_set`, `protocol_menstrual_record`
- `protocol_psp_key_operate`, `protocol_psp_sleep_data*`, `protocol_psp_sleep_score*`
- `protocol_ring_alarm_vibrate_notify_operate`, `protocol_ring_click_measure_operate`, `protocol_ring_motion_recognition_operate`, `protocol_ring_remind_mark_operate`

### Exercise, Sport & GPS
- `protocol_exercise_control_operate`
- `protocol_exercise_func_support_reply`
- `protocol_exercise_gps_info` / `protocol_exercise_gps_info_reply`
- `protocol_exercise_sync_realtime_info`
- `protocol_exercise_heart_rate_zone`, `protocol_exercise_heart_rate_zone_inquire_reply`
- `protocol_exercise_intelligent_recognition`, `protocol_exercise_intelligent_recognition_inquire_reply`
- `protocol_exercise_sport_mode_sort_inquire_reply`, `protocol_exercise_sporting_param_sort_inquire_reply`
- `protocol_exercise_support_target_inquire_reply` / `protocol_exercise_support_target_operate`
- `protocol_exercise_target`, `protocol_exercise_target_inquire_reply`, `protocol_exercise_target_operate`
- `protocol_exercise_total_mileage_inquire_reply` / `protocol_exercise_total_mileage_operate`
- `protocol_exercise_vo2max_info`, `protocol_vo2max_history`
- `protocol_exercise_action_list_operate`, `protocol_action_list_inquire_reply`
- `protocol_exercise_course_list_inquire_reply` / `protocol_exercise_course_list_operate`
- `protocol_sport_adjust_inquire_reply`
- `protocol_sport_prescription_config_inquire_reply` / `protocol_sport_prescription_config_operate`
- `protocol_sport_prescription_record_inquire_reply` / `protocol_sport_prescription_record_operate`
- `protocol_training_load_inquire_reply`, `protocol_training_load_item`, `protocol_training_load_operate`

### Offline Maps, Geo & Ephemeris (AGNSS)
- `protocol_offline_map_inquire_reply` / `protocol_offline_map_operate`
- `protocol_geobin_inquire_reply`, `protocol_geobin_list_item`, `protocol_geobin_operate`
- `protocol_route_map_inquire_reply`
- `routeNavigationSwitch.pb.dart`

### Watch Faces, Apps, Cards & QR
- `protocol_watch_dial_plate_inquire_reply`, `protocol_watch_dial_plate_list_item`, `protocol_watch_dial_plate_operate`
- `protocol_app_list_inquire_reply`
- `protocol_min_program_inquire_reply`, `protocol_min_program_list_item`
- `protocol_quick_card_inquire_reply` / `protocol_quick_card_operate`
- `protocol_qr_code_list_inquire_reply`
- `protocol_nfc_card_inquire_reply`
- `protocol_font_manage_inquire_reply`
- `protocol_alipay_net_operate`

### Notifications, Calls, Contacts & Quick Reply
- `protocol_call_remind`, `protocol_call_remind_status`, `protocol_call_switch`, `protocol_call_switch_inquire_reply`
- `protocol_frequent_contacts_inquire_reply`, `protocol_frequent_contacts_item`, `protocol_frequent_contacts_operate`
- `protocol_emergency_contacts_inquire_reply`, `protocol_emergency_contacts_item`, `protocol_emergency_contacts_operate`
- `protocol_message_appid_status_inquire_reply`
- `protocol_message_notify_data`, `protocol_message_notify_data_inquire_reply`, `protocol_message_notify_func_support_reply`
- `protocol_message_notify_switch`, `protocol_message_notify_switch_ext_item`, `protocol_message_notify_switch_inquire_reply`, `protocol_message_notify_switch_item`
- `protocol_message_reply_list_inquire_reply` / `protocol_message_reply_list_operate`, `protocol_message_reply_send_operate`
- `protocol_notice_update_operate`
- `protocol_ios_whatsapp_operate`

### Alarms, Focus, Reminders & Calendar
- `protocol_alarm_inquire_reply`, `protocol_alarm_operate`, `protocol_set_alarm_item`
- `protocol_disturb_inquire_reply`, `protocol_disturb_operate`, `protocol_disturb_switch_inquire_reply`, `protocol_set_disturb_item`
- `protocol_focus_mode_inquire_reply` / `protocol_focus_mode_operate`, `protocol_focus_sleep_mode`
- `protocol_calendar_inquire_reply` / `protocol_calendar_operate`
- `protocol_schedule_inquire_reply`, `protocol_schedule_item`
- `protocol_standing_remind_inquire_reply`, `protocol_standing_remind_operate`, `protocol_standing_remind_set`
- `protocol_drink_water_inquire_reply` / `protocol_drink_water_operate`
- `protocol_hydrate_assistant_*` (`inquire_reply`, `setting_inquire_reply`, `support_reply`, `update_notify_operate`)
- `protocol_water_assistant_inquire_reply` / `protocol_water_assistant_operate`
- `protocol_medicine_remind_inquire_reply`
- `protocol_good_morning_inquire_reply` / `protocol_good_morning_operate`
- `protocol_prayer`, `protocol_prayer_inquire_reply`
- `protocol_remind_mark_switch_operate`, `protocol_remind_switch_inquire_reply`

### Weather & World Clock
- `protocol_weather_inquire_reply`, `protocol_weather_operate`
- `protocol_weather_detail_data_item`, `protocol_weather_future_item`, `protocol_weather_hour_weather_item`, `protocol_weather_moon_item`, `protocol_weather_sunrise_item`
- `protocol_world_time_inquire_reply`, `protocol_world_time_item`, `protocol_world_time_operate`

### Music & Media
- `protocol_music_control_operate`
- `protocol_music_file_inquire_reply`, `protocol_music_file_item`, `protocol_music_file_operate`

### Voice Assistant, Alexa, AI & Translation
- `protocol_voice_assistant_dial_operate`, `protocol_voice_assistant_function_table`, `protocol_voice_assistant_inquire_reply`, `protocol_voice_assistant_result_operate`, `protocol_voice_assistant_status_operate`, `protocol_voice_assistant_string_operate`, `protocol_voice_assistant_tran_operate`
- `protocol_alexa_alarm_*`, `protocol_alexa_config_*`, `protocol_alexa_notify_status_*`, `protocol_alexa_reminder_*`, `protocol_alexa_result_operate`, `protocol_alexa_status_operate`, `protocol_alexa_timer_*`, `protocol_alexa_tran_operate`, `protocol_alexa_weather_*`
- `protocol_ai_feature_config`, `protocol_ai_feature_notify_operate`, `protocol_ai_feature_reply`
- `protocol_translation_assistant_config_info_operate`, `protocol_translation_assistant_manual_send_operate`, `protocol_translation_assistant_result_operate`
- `protocol_skill_app_jump_operate`, `protocol_skill_app_list_inquire_reply`, `protocol_skill_control_exercise_operate`, `protocol_skill_control_template_operate`, `protocol_skill_naptimer_inquire_reply`, `protocol_skill_phone_call_operate`, `protocol_skill_timer_inquire_reply`, `protocol_skill_timer_operate`, `protocol_skill_weather_operate`

### File Transfer, OTA, Logs & Misc
- `protocol_active_ota_item`, `protocol_active_ota_operate`
- `protocol_multifile_tran_control_operate`
- `protocol_log_tran_operate`
- `protocol_wtm_download_operate`
- `protocol_http_request`
- `protocol_fifa`, `protocol_fifa_operate`

### Sync Protobuf Models (`creekbusiness/proto/`)
`SyncActivity`, `SyncGoal`, `SyncHeartRate`, `SyncHeartRateVariability`, `SyncNoise`, `SyncPressure`, `SyncRespiratory`, `SyncSleep`, `SyncSpo`, `SyncSpoBySecond`, `SyncSport`, `SyncTemperatureInfo`, `SportParam`, `SportDeleteParam`, `Param`, `ParamPage`, `ProtobufResult`.

---

## 3. Cloud HTTP API Endpoints (Watch / Device-Related)

### Base URLs (Production)
- `https://cloud-global.creekcould.com`
- `https://cloud-frankfurt.creekcould.com`
- `https://cloud-hk.creekcould.com/fitbeing/`
- `https://cloud-nanjing.creekcould.com/v1/chat`
- `https://open.creekcould.com`
- `https://h5.fitbeing.com/v2`
- `https://strava.fitbeing.com`
- `https://traniningpeaks.fitbeing.com/#/empower`

### `/service-device/` (Device, Firmware, Ephemeris, Weather, Music, AI)
- `/service-device/v1/device/bind`
- `/service-device/v1/device/bluetooth`
- `/service-device/v1/device/isExistInstructions` *(POST `{"firmwareIdList": [4058]}` → verified `200 OK`)*
- `/service-device/v1/device/online/music/classify`
- `/service-device/v1/device/reportMusicCount`
- `/service-device/v1/device/upgrade/record/reportedDeviceUpgrade`
- `/service-device/v1/upgrade` *(POST `DeviceUpgradeRequestModel`, raw `Authorization` token → verified `200 OK` on `cloud-ohio.creekcould.com`)*
- `/service-device/v1/model/color` *(POST; requires `firmwareId` + `colorSnCode`)*
- `/service-device/v1/timezone/pages` *(POST `{"pageNo": 1, "pageSize": 5}` → verified `200 OK`)*
- `/service-device/v1/weather/geocode/geo-`
- `/service-device/v1/weather/location/search`
- `/service-device/v1/weather/weatherCollect`
- `/service-device/v1/voiceAssistant`
- `/service-device/v1/appExceptRule/enabled`
- `/service-device/v1/medal/all`
- `/service-device/v1/medal/record`
- `/service-device/v1/sportPrescription/collectDataList`
- `/service-device/v1/sportPrescription/createUser`
- `/service-device/v1/sportPrescription/reportCollectData`
- `/service-device/v1/chat` (+ `/agentCourseJson`, `/agentCourseStatus`, `/agentUseRecord`, `/config`, `/history/title`, `/model/list`, `/notice/analyze`, `/notice/analyzeSport`, `/notice/detail`, `/retryTrainingPlanCourse`, `/trainingPlanSurplusNum`)
- `/service-device/v2/config/updateTime` *(POST `{"firmwareId", "functionType"}`)*
- `/service-device/v2/ephemeris/offLineTime` *(GET `?ephemerisType=UC6228CI` → verified `200 OK`, returns signed S3 `.agnss` URL)*
- `/service-device/v2/ephemeris/realTime` (AGNSS real-time ephemeris)

### `/service-parts/` (Watch Faces / Dials)
- `/service-parts/v1/dial/classify/isUpdate` *(POST `{"appFrameVersion", "customerCode", "firmwareFrameVersion", "firmwareId", "lastUpdateTime"}`)*
- `/service-parts/v1/dial/classify/pb/list`
- `/service-parts/v1/dial/listFirmware` *(POST `{"appFrameVersion", "customerCode", "firmwareFrameVersion", "firmwareId", "snCode"}` → verified `200 OK`, returns dial catalog & S3 `.zip` URLs)*
- `/service-parts/v1/dial/pages` *(POST `{"appFrameVersion", "customerCode", "dialClassifyId", "firmwareFrameVersion", "pageNum", "pageSize", "snCode"}`)*
- `/service-parts/v1/dial/profile`

### `/service-health-data/` (Watch Health & Workout Sync)
- `/service-health-data/v1/activity`
- `/service-health-data/v1/cardioFitness`, `/cardioFitnessResult`
- `/service-health-data/v1/footballAnalysis`
- `/service-health-data/v1/goal`
- `/service-health-data/v1/healthSnap`, `/healthSnap/add`
- `/service-health-data/v1/heart-rate`, `/heart-rate-variability`
- `/service-health-data/v1/noise`, `/pressure`, `/respiratory`, `/sleep`, `/spo/second`, `/temperatureInfo`, `/trainingLoad`
- `/service-health-data/v1/sport`, `/sport/getSportInfo`, `/sport/getSportPage`
- `/service-health-data/v1/sportPlan/{add,change,del,existDefault,list,setTop,summary}`

### Routes & Offline Maps (`/service-user/v1/...`)
- `/service-user/v1/offlineMap`, `/create`, `/pages`, `/routeProxy`, `/update`
- `/service-user/v1/route`, `/listById`, `/save`, `/update`
- `/service-user/v1/report/dial/download/records`
- `/service-user/v1/report/location`
- `/service-user/v1/logGrab/reportLog`

---

## 4. Related Documentation & Remaining Unknowns

See also:
- [wire_protocol.md](wire_protocol.md) — **Verified wire framing** (`0xC1`/`0xC2`/`0xC3`, `CRC-16/CCITT-FALSE` LE), **19 live `cmd_id`s**, live `protocol_function_table`, and installed watch faces from `btsnoop_hci_202612211252.cfa`.
- [protocol_architecture.md](protocol_architecture.md) — Dart 3.9.2 runtime details, `creek_blue_manage` module map, 82 protobuf modules, and 179 cloud network files.
- [native_libs_and_channels.md](native_libs_and_channels.md) — All Creek native `.so` libraries (including `libcreekActRes.so`, `libcreek_gnss_algorithm.so`, `libgojni.so`) and all Android `MethodChannel` / `EventChannel` bridges.
- [btalk_gatt_info.py](../scripts/btalk_gatt_info.py) — Read-only BlueZ D-Bus GATT inspector for `F4:4E:FD:A2:F2:6F`.
- [parse_creek_btsnoop.py](../scripts/parse_creek_btsnoop.py) — Creek frame reassembler & CRC-16 verifier for `btsnoop` captures.

### Items Requiring a Live Android HCI Snoop Log (Not Recoverable from Static Metadata)
- Exact **numeric `cmd_id` values** and **wire framing** (header bytes, CRC, chunking) on `00000ff0` (`00000001` write / `00000002` notify) — compiled into ARM64 AOT code in `cmd_id_manager.dart` / `creek_command_protocol.dart`.
- Exact **HTTP methods / request & response schemas** for the `/service-device/`, `/service-parts/`, and `/service-health-data/` endpoints.
- Exact subset of the 262 `protocol_*` endpoints enabled by **Btalk 3 GPS (`leopard`)** in its live `protocol_function_table` response.
- Whether `0000ffd0` (`ffd1`/`ffd2`/`ffd3`) is used by FitBeing or only by Actions Semiconductor firmware/debug tools.
