# FitBeing 2.8.15 — Creek Wearable Protocol Architecture

## 1. Runtime & Snapshot Details
- **Package:** `com.watchic.app` (`Fitbeing_2.8.15.xapk`)
- **Framework:** Flutter with **Dart 3.9.2 (stable)** (`android_arm64`, built `Wed Aug 27 03:49:40 2025 -0700`)
- **BLE stack:** `flutter_blue_plus` wrapped by `package:creek_blue_manage` (159 Dart source files)
- **Serialization:** Protobuf (`package:creek_protobuf_plugin`: 82 `.pb.dart` + 4 `.pbenum.dart` modules, plus `package:creekbusiness/proto/` sync models)

## 2. Core Protocol Modules (`package:creek_blue_manage/`)
- **Transport & Framing:**
  - `cmd_id_manager.dart` (`cmdId`, `cmdIdToCoding`, `cmdIdToDecoding`)
  - `creek_command_protocol.dart` (`CreekCommandProtocol`)
  - `creek_head_model.dart`
  - `creek_foundation_command.dart`
  - `creek_parsiong.dart`
  - `creek_transport_Interconnection.dart`
  - `creek_retry.dart`, `creek_listen.dart`, `byte_array/byte_array.dart`
- **Device & Connection Management:**
  - `device_manage/creek_device_connection.dart`
  - `device_manage/creek_device_data_channel.dart` (`characteristicToSetNotifyValue`, `characteristicToWriteValue`, `listenCharacteristicValue`, `sppConnectDataListen`, `sppDataListen`)
  - `device_manage/creek_device_service_discovery.dart` (`deviceToDiscoverServices`, `_updateTransferMtu`)
  - `device_manage/creek_device_scan.dart`, `creek_shared_scan_manager.dart`, `creek_shared_connection_manager.dart`, `creek_auto_connect_retry_controller.dart`, `creek_device_strategy.dart`, `creek_device_system_state.dart`, `creek_connection_error*.dart`
  - `scanBind/creek_scan_bind.dart`
- **Sync & Data Pipelines:**
  - `sync/creek_{snyc,sync_command,sync_data,sync_manage,sync_protocol,sync_tool}.dart`
  - `db/` (SQLite/Isar models for activity, HR, HRV, SpO2, SpO2-second, sleep, sleep stages, Philips sleep, stress, EDA stress, noise, respiratory, temperature, core temperature, goals, exercise targets, sport, sync state/time)
- **Feature Subsystems:**
  - `active_ota/creekActiveOtaManager.dart` (OTA firmware update)
  - `ephemeris/creekEphemerisManage.dart`, `creek_ephemeris_manager_new.dart` (AGNSS ephemeris upload)
  - `offlineMap/creekOfflineMapManager.dart`
  - `music/creekMusicManager.dart`, `creekMusicModel.dart`
  - `calendar/creekCalendarManage.dart`, `phonebook/creekPhoneManage.dart`
  - `super_message/messages/` (Notification forwarding)
  - `alexa/` (`alexa_upload.dart`, `creek_alexa_command.dart`, `creek_alexa_protocol.dart`, `creek_receive_alexa_server.dart`, `voice_upload.dart`)
  - `voice/ble_voice_protocol.dart`
  - `sensor/creek_sensor_{command,protocol}.dart`
  - `workout/creekWorkoutManager.dart`, `creek_ai_training_course.dart`
  - `gnss_algorithm/`, `icon/`, `download/`, `upload/`, `ride/` (`creek_socket.dart`, `ride_command.dart`)
- **HTTP Layer:**
  - `http/SDK_API.dart`, `http/creek_base_http_head_model.dart`, `http/http_request.dart`, `http/model/creek_{analyze,upgrade}_model.dart`

## 3. Protobuf Module Index (`package:creek_protobuf_plugin/protobuf/`)
82 `.pb.dart` modules:
`activeOta`, `alarm`, `alexa`, `alipay`, `appList`, `appSleep`, `appTable`, `applets`, `binding`, `bloodPressure`, `calendar`, `call`, `card`, `cardioFitness`, `commonError`, `contacts`, `contactssos`, `deviceinfo`, `disturb`, `event`, `exerciseSupport`, `exerciseTarget`, `findphone`, `focus`, `font`, `geo`, `gesture`, `health`, `healthRealtime`, `healthhead`, `healthsnapshot`, `hotKey`, `hrBroadcastSwitch`, `hydrateAassistant`, `irCalibrationButton`, `language`, `log`, `medicine`, `menstrual`, `message`, `monitor`, `morning`, `motorPreview`, `mtu`, `multifileTran`, `music`, `nfcCard`, `offlineMap`, `onekeyMeasure`, `passcodePage`, `prayer`, `protocol_fifa`, `pspkey`, `qrcodeList`, `ring`, `routeNavigationSwitch`, `schedule`, `screen`, `sensor`, `skill`, `sleepMonitor`, `sport`, `sportPrescription`, `standing`, `system`, `table`, `time`, `tracking`, `trainingLoad`, `update`, `userinfo`, `voice`, `volumeAdjust`, `watchSensor`, `watchdial`, `watchdirection`, `waterAssistant`, `waterMonitor`, `weather`, `whatsapp`, `wordtime`, `wtm`.

4 `.pbenum.dart` modules:
`enums`, `exerciseTarget`, `motorPreview`, `pspkey`.

Helper module:
`package:creek_protobuf_plugin/func_table.dart`

## 4. Cloud Network Layer (`package:creek_app/app/datas/manager/network/`)
179 Dart files, organized around:
- **Core DAOs (`dao/`):** `device_dao`, `healthDao`, `health_snap_dao`, `sport_record_dao`, `sport_prescription_dao`, `offline_map_dao`, `route_dao`, `server_node_dao`, `training_goal_dao`, `TrainingPlanDao`, `course_dao`, `ai_dao`, `upload_dao`, `download_dao`, `user_dao`, `app_log_dao`, `i18n_dao`, `about_brand_dao`, `activity_challenge_dao`, `dynamic_dao`, `football_analysis_dao`, `leaderboard_dao`, `matches_updates_dao`, `team_dao`
- **Device Requests (`request/device/`):** `alexa_language_request`, `all_dial_list`, `bind_data`, `city_list`, `device_bluetooth`, `device_config_update_time`, `device_manual_request`, `device_upgrade`, `dial_list`, `dial_market`, `dial_profile`, `dial_update`, `geo`, `model_color`, `music_list`, `music_report`, `ofline_real_time`, `real_time`, `timeline_report`, `timezone_list`, `update_chat_history_title`, `upload_DeviceUpdateReported`, `weather_collect`
- **Health Requests (`request/health/`):** `activity`, `cardioFitness`, `cardioFitnessResult`, `goal`, `heartRate`, `hrv`, `noise`, `pressure`, `respiratory`, `sleep`, `spo`, `sport`, `temperatureInfo`, `trainingLoad`
- **Auth/Interceptor:** `interceptor/token_interceptor.dart`, `error/error_code.dart`

## 5. Practical Next Step for Wire-Level Details
Dart 3.9.2 AOT strips field-level `.proto` reflection and compiles `cmdIdToCoding`/`cmdIdToDecoding` tables into ARM64 machine code in `libapp.so`. The fastest, most reliable way to observe:
1. Exact wire header / CRC / chunking format on `00000ff0` (`00000001` write / `00000002` notify)
2. Exact numeric `cmd_id` values used by the watch
3. Which subset of the 262 `protocol_*` endpoints **Btalk 3 GPS (`leopard`)** enables in `protocol_function_table`

is to capture an **Android Bluetooth HCI snoop log** (`btsnoop_hci.log`) while FitBeing connects and syncs once with the watch, then inspect it in `tshark` / Wireshark (already installed).
