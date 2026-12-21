# Creek Wearable BLE Wire Protocol (Verified on Btalk 3 GPS)

Source: Live capture `captures/bluetooth/btsnoop_hci_202612211252.cfa` (`190/190` frames reassembled, `0` inflight).  
Transport: BLE Service `00000ff0-0000-1000-8000-00805f9b34fb`
- **TX (Phone → Watch):** Char `00000001` (ATT handle `0x0026`, `write-without-response`)
- **RX (Watch → Phone):** Char `00000002` (ATT handle `0x0028`, `notify`, CCCD handle `0x0029`)

---

## 1. Frame Format

### Single / First Packet (`ctrl = 0xC1`)
```
Offset  Size  Endian  Field
0       1     -       ctrl      : 0xC1 = single or FIRST fragment
1       1     -       seq       : 0x00..0x7F (TX), 0x80..0xFF (RX)
2       1     -       dir/type  : 0x01 = request (TX), 0x00 = reply/event (RX)
3       1     -       version   : 0x01
4       2     BE      cmd_id    : 16-bit command identifier
6       2     LE      total_len : frame length (header + payload; EXCLUDES 2-byte CRC on RX)
8       3     -       reserved  : 00 00 00 (RX sets byte 10 = 0x01 on unsupported/error replies)
11      var   -       payload   : Protobuf-encoded message body
end-2   2     LE      crc16     : CRC-16/CCITT-FALSE (poly 0x1021, init 0xFFFF, no reflect, xorout 0x0000)
                                  computed over bytes [0 : len-2]
```

### Continuation Packets (MTU = 244 bytes payload negotiated via `0x0022`)
```
Offset  Size  Field
0       1     ctrl : 0xC2 = middle fragment, 0xC3 = final fragment
1       1     seq  : matches initial 0xC1 packet
2       var   continuation bytes
```

### CRC-16 Behavior Observed
- **RX (Watch → Phone):** `len(frame) == total_len + 2`; trailing 2 bytes are **CRC-16/CCITT-FALSE (LE)** verified across captured responses.
- **TX (Phone → Watch):** Requests either omit the CRC trailer (`len(frame) == total_len`) or carry `00 00` for empty-payload inquiries (`len(frame) == 13`, `total_len == 11`).

---

## 2. Verified `cmd_id` Map (19 Observed Commands)

| `cmd_id` | Dec | Protobuf Role | TX | RX | `rsv[2]` | Summary / Verified Fields |
|----------|-----|---------------|----|----|----------|---------------------------|
| `0x0001` | 1 | `protocol_device_info` | 10 (0B) | 10 (134B) | `0` | `deviceId=4058` (`0x0fda`), BLE/BT MAC `F4:4E:FD:A2:F2:6F`, chip/fw `"UC6228CI"`, screen `466×466` (radius `233`), nested battery/hw blocks |
| `0x0002` | 2 | `protocol_device_time_operate` | 3 (25B) | 3 (0B) | `0` | `{op=2, time={year, month, day, hour, min, sec, weekday, unix_ts, tz_offset_min}}` |
| `0x0003` | 3 | `protocol_user_info` | 5 (64B) | 5 (62B) | `0` | `{op=1, personal_info={height_cm, weight_x100, sex, year, month, day}, preferences={...}, goal_setting={exercise_min, stand_h, cal, steps, dist_m, ...}}` |
| `0x0005` | 5 | `protocol_bind_operate` / `reply` | 3 (4B) | 6 (0B/22B) | `0` | Handshake/bind status; RX returns MAC + device info bytes |
| `0x000e` | 14 | `protocol_health_get_data_size` | 4 (0B/42B) | 4 (5B/16B) | `0` | Queries pending sync data counts for types `0, 1, 2, 3, 4, 5, 7` |
| `0x000f` | 15 | `menstrual` | 2 (0B) | 2 (4B) | `0` | RX `{2=1, 3=""}` |
| `0x0010` | 16 | **`update`** (`protocol_event_report`) | 0 | 3 (4B) | `0` | `{1=eventId (3 = EVENT_ID_SYNC_DATA), 2=eventKey (0, 8, 9, 15 observed)}` |
| `0x0011` | 17 | `music` | 7 (10B/22B) | 7 (0B) | `0` | TX `{2=2, 3=0, 4=0, 5=0, 6="", 7=""}` |
| `0x0015` | 21 | **`sportType`** (supported sports / adjust) | 3 (0B) | 3 (97B) | `0` | Exact sport/feature flags enabled on `Btalk 3 GPS` (see Section 3) |
| `0x0016` | 22 | **`watchDial`** (`protocol_watch_dial_plate_inquire_reply`) | 5 (0B) | 5 (252B) | `0` | Installed watch faces + storage info (see Section 4) |
| `0x001e` | 30 | **`table` / `appTable`** (`protocol_function_table`) | 3 (0B) | 3 (165B) | `0` | 32 sub-message entries with feature/version codes (`2048`, `3072`, `3328`, `3840`, `4608`, `4865`, `5888`, `6144`, `6656`, `6912`, `7168`, `7936`, `8960`, `9472`, `9728`, `9984`) |
| `0x0022` | 34 | `mtu` | 3 (0B) | 3 (5B) | `0` | `{1=1, 2=244}` (244-byte max ATT payload) |
| `0x0027` | 39 | `track` (unsupported) | 2 (0B) | 2 (0B) | **`1`** | Watch returns unsupported status |
| `0x0030` | 48 | `waterAssistant` (unsupported) | 4 (0B) | 4 (0B) | **`1`** | Watch returns unsupported status |
| `0x0039` | 57 | `cardioFitness` (unsupported) | 4 (0B) | 4 (0B) | **`1`** | Watch returns unsupported status |
| `0x003f` | 63 | `trainingLoad` (unsupported) | 4 (0B) | 4 (0B) | **`1`** | Watch returns unsupported status |
| `0x010e` | 270 | `health` (`sub=1`, bulk sync) | 24 | 24 (2–547B) | `0` | Multi-fragment health record transfer (`0x0100 \| 0x0e`) |
| `0x0113` | 275 | `message` push (`protocol_message_notify_data`) | 1 (69B) | 1 (0B) | `0` | Push notification (`0x0100 \| 0x13`): `{1=2, 2=0, 3=0, 4=app_type, 5=title, 6=body, 8=package_name}` |
| `0x032a` | 810 | `voice_assistant` (unsupported) | 5 (0B) | 5 (0B) | **`1`** | `0x0300 \| 0x2a`; watch returns unsupported status |

See [cmd_id_table.md](cmd_id_table.md) for the complete **142/143 `CmdId` enum table** extracted from `cmd_id_manager.dart` via `blutter`.

---

## 3. Live `Btalk 3 GPS` (`leopard`, `deviceId=4058`) Capability Table (`0x0015`)

Enabled protobuf field numbers in `protocol_function_table`:
- `1 = 5` (protocol/table version)
- `= 1`: fields `2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15, 17, 18, 19, 21, 22, 23, 26, 27, 28, 39, 45, 46, 48, 49, 54, 60, 66, 67, 68, 69, 83, 84, 87`

*(Note: `spo2SecondIsSupport` was also logged as `false` in FitBeing runtime logs.)*

---

## 4. Installed Watch Faces (`0x0016` Reply)
- Storage reported: `total = 3,112,960 B` (`~3.0 MB`), `free = 1,474,560 B` (`~1.4 MB`), max slots = `12`, installed = `7`, active = `CW07B_0415_01.bin`
- Installed files:
  1. `CW06G_187_04@LC.bin` (262,144 B)
  2. `Fun061101_02.bin` (163,840 B)
  3. `bymm_1023_03.bin` (131,072 B)
  4. `Cla06_1127_13.bin` (229,376 B)
  5. `Cla06_1208_41.bin` (98,304 B)
  6. `Twisted061109_02.bin` (360,448 B)
  7. `CW07B_0415_01.bin` (229,376 B, **active**)

---

## 5. Additional Live Logcat Findings (`captures/live_session.log`)

- **Cloud Device Model ID:** `4564058` (`Global.deviceModel?.deviceId`, vs BLE hardware ID `4058` / `0x0fda`)
- **AGNSS / AGPS Ephemeris:** File format `UC6228CI-<timestamp>.agnss` (e.g. `UC6228CI-20261221103510020.agnss`), sync types `EphemerisSyncType.all` and `EphemerisSyncType.onLineEphemerisSync`
- **Screen / Wrist-Raise Protobuf Schema (`protocol_screen_brightness_inquire_reply`):**
  ```
  funcTable: 3
  operate: INQUIRE
  level: 29
  showInterval: 10            # screen-on duration (seconds)
  nightAutoAdjust: { switchFlag: true, startHour: 19, endHour: 8 }
  raiseWristSwitchFlag: true  # wake on wrist raise
  aodTimeSetting: { startHour: 8, endHour: 22 }
  ```
- **BLE Connection Parameters (`onConnectionUpdated`):**
  - Active/transfer: `interval=12` (15 ms), `latency=0`, `timeout=200` (2 s)
  - Idle: `interval=48` (60 ms), `latency=1`, `timeout=400` (4 s)
- **Watch Notification Events (`0x0010`):** `eventId: EVENT_ID_SYNC_DATA`, observed `eventKey` values `0, 8, 9, 15`

