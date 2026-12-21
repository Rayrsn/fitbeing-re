# FitBeing 2.8.15 — Native Libraries & Android Plugin Channels

## 1. Key Native Libraries (`split_0.apk` → `lib/arm64-v8a/`)

| Library | Role | Notable Exports |
|---------|------|-----------------|
| `libapp.so` (77.7 MB) | Flutter/Dart AOT application & Creek Wearable SDK (`creek_blue_manage`, `creek_protobuf_plugin`, `creekbusiness`, `creek_app`) | `_kDartVmSnapshotData` (`0x340`), `_kDartIsolateSnapshotData` (`0x4a80`), `_kDartVmSnapshotInstructions` (`0x2150000`), `_kDartIsolateSnapshotInstructions` (`0x2166940`) |
| `libflutter.so` (11.0 MB) | Flutter engine (`Dart 3.9.2 (stable)`, `android_arm64`, built Aug 27 2025) | Flutter runtime |
| `libcreekActRes.so` (1.9 MB) | Actions Semiconductor (`10D6`) watch-face/resource encoder (BMP/image/index8) | 1,348 exports (`adler32`, `bmp_decode`, `bmp_encode`, ...) |
| `libindexconvert.so` (1.8 MB) | Indexed-color image converter for watch faces | 1,282 exports (`bmp_decode`, `bmp_encode`, ...) |
| `libhisilicon_image.so` (1.0 MB) | HiSilicon watch image/Lottie/LZ4 converter | 106 exports (`hi_convert_rgba`, `hi_lottie_convert_json`, `hisi_private_LZ4_compress`) |
| `libcreek_gnss_algorithm.so` (11 KB) | GNSS/GPS track post-processing | `alg_gnss_init`, `alg_gnss_process`, `get_gnss_alg_version` |
| `libcreek_opus_core.so` (546 KB) | Opus audio job wrapper for watch voice/Alexa | `creek_opus_abi_version`, `creek_opus_job_{create,step,finish,abort,destroy,error,value}` |
| `libopus_bridge.so` (390 KB) | Opus/CELT codec library | 369 exports |
| `libsleep_stage_algorithm.so` (9 KB) | On-phone sleep staging algorithm | `sleep_stage_algorithm` + helper queue/threshold functions |
| `libpsp.so` / `libpspjni.so` | Philips Sleep/Physiology SDK (`com.philips.psp.jniwrapper.NativePSP`) | `PSP_Initialise`, `PSP_Process`, `PSP_SetSensorSamples`, `PSP_GetMetric`, `PSP_Terminate` |
| `libgojni.so` (19.6 MB) | Go-based WhatsApp client/bridge (`com.creek.whatsapp.wamobile.Wamobile`) — **not** the watch BLE protocol | 52 `Java_com_creek_whatsapp_wamobile_Wamobile_*` exports |

*(Other bundled third-party libs: `libAMapSDK_MAP_v11_2_000.so`, `libmapbox-{common,maps}.so`, `libMicrosoft.CognitiveServices.Speech.*.so`, `libav*.so`/`libmpv.so`/`libffmpegkit*.so`, `libonnxruntime*.so`, `libisar.so`, `libmmkv.so`, `libpag.so`, `libsbc.so`, `libXClz4.so`.)*

---

## 2. Android Platform Channels (`MethodChannel` / `EventChannel`)

| Channel Name | Java/Kotlin Plugin Class | Observed Methods / Events |
|--------------|--------------------------|---------------------------|
| `creek_blue_manage` | `com.example.creek_blue_manage.CreekBlueManagePlugin` + `CreekMethodChannelHolder` | `endCall`, `registerPhoneState`, `sendSms`, `getAppLifecycleState`, `getTimeZoneName`, `isCalendarPermissionGranted`, `isContactPermissionGranted`, `isSmsPermissionGranted`, `requestCalendarPermissions`, `requestPermission`; callback `onAppLifecycleChanged` |
| `creek_gnss_algorithm` | `com.creek.creek_gnss_algorithm.CreekGnssAlgorithmPlugin` | `getVersion`, `init`, `process` |
| `creek_index_convert` | `com.example.creek_index_convert.CreekIndexConvertPlugin` | `convertImageToIndex8` |
| `creek_alexa_plugin` | `com.creek.alexa.creek_alexa_plugin.CreekAlexaPlugin` | Registered channel (no literal string switch matched) |
| `creek_voice_assistant` | `com.example.creek_voice_assistant.CreekVoiceAssistantPlugin` | Registered channel (no literal string switch matched) |
| `creekhealth` | `com.example.creekhealth.CreekhealthPlugin` | Callbacks `onLaunchMiniProgramResponse`, `onOauthCodeReceived`, `wechatLog` |
| `core_plugin` | `com.creek.app.core_plugin.CorePlugin` | `appIsExist`, `getAllMusicFiles`, `getAllMusicFilesWithStatus`, `getSystemMusicListFiles`, `getDeviceName`, `getMetadata`, `get{Alarms,DCIM,Documents,Downloads,Movies,Music,Notifications,Pictures,Podcasts,Ringtones}Path`, permission & SIM/GMS checks, `installApkFromCache`, `huaweiShare*` |
| `whatsapp_plugin` / `whatsapp_plugin_events` | `com.creek.whatsapp_plugin.WhatsappPlugin` | WhatsApp bridge method & event channels |
| `photo_picker_plugins` | `com.creek.app.MainActivity` | `isPhotoPickerAvailable`, `pickSingleImage`, `pickMultipleImages` |
| `azure_speech` | `com.example.azure_speech.AzureSpeechPlugin` | Azure Speech plugin |
| `flutter_silero_vad` | `com.example.flutter_silero_vad.FlutterSileroVadPlugin` | Voice activity detection |
