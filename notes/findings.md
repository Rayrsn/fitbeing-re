# FitBeing 2.8.15 — Findings Ledger

## Initial Inventory

- **Source archive:** `Fitbeing_2.8.15.xapk` (196M, SHA-256 `e9002aa9560123f35704ae1d66702b9d1ae1cbe819b69ae09d88ce3fd855d2ab`)
- **Structure:** 5 split APKs (`base.apk`, `split_0.apk`–`split_3.apk`).
- **Observed framework:** Flutter (`assets/flutter_assets/` in `base.apk`; `lib/arm64-v8a/libapp.so`, `libflutter.so`, `libflutter_avif.so` in `split_0.apk`).
- **Target ABI:** `arm64-v8a` (only ABI present in `split_0.apk`).
- **DEX files:** 9 (`classes.dex`–`classes9.dex`) in `base.apk`.
- **Native libraries:** 54 `.so` files in `split_0.apk` (notable entries include `libAMapSDK_MAP_v11_2_000.so`, `libMicrosoft.CognitiveServices.Speech.*.so`, `libXClz4.so`, `libapp.so`, `libflutter.so`).
- **Note on React markers:** Two hits in `base.apk` matched `reactor` (`io.projectreactor`), not React Native.

## Investigation Checklist

- [ ] Verify APK signatures (`base.apk` and split APKs).
- [x] Identify Flutter engine / Dart SDK version (`Dart 3.9.2 (stable)`, `android_arm64`).
- [x] Decode `AndroidManifest.xml` (package `com.watchic.app`, permissions, components).
- [x] Inventory native `.so` libraries and Android `MethodChannel` / `EventChannel` bridges — see [native_libs_and_channels.md](native_libs_and_channels.md).
- [x] Map BLE GATT, Classic BT/SPP, 262 `protocol_*` endpoints, and Cloud HTTP APIs — see [watch_endpoints.md](watch_endpoints.md) and [protocol_architecture.md](protocol_architecture.md).
- [x] Scan live `Btalk 3 GPS` (`F4:4E:FD:A2:F2:6F`, model `leopard`, Actions `10D6:B009`) and dump full GATT table.
- [x] Capture an Android `btsnoop_hci_202612211252.cfa` while FitBeing connects to `Btalk 3 GPS`, reassemble all **190/190 frames**, verify **CRC-16/CCITT-FALSE (LE)**, decode **19 unique `cmd_id`s**, and extract live `device_info` (`4058`, `UC6228CI`, `466×466`), `protocol_function_table`, and watch face list — see [wire_protocol.md](wire_protocol.md) and [parse_creek_btsnoop.py](../scripts/parse_creek_btsnoop.py).
