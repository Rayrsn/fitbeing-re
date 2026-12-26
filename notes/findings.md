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

## `v1.0.6` Firmware & `krono-emu` Input/Gesture Findings (2026-12-26)

Full chronicle: [docs/STORY.md](../docs/STORY.md).

- **OOBE `view_cache` list (`0x101b_5400`, `dsc->list` at `0x101b_542c`):** `[157, 75, 80]` (`0x9d` `bind_welcome_view` @ `0x1009_8510`, `0x4b` `appguide_view` QR @ `0x1009_027c`, `0x50`).
- **Additional view entries:** `welcome_view_handler` (`0x1008_5945`) at `0x1000_03f0` (view `0x93` / 147); `binding_view_handler` (`0x1009_a235`) at `0x1000_0750` (view `0xd1` / 209, case table at `0x101a_f770`).
- **`ui_service` display vsync callback (`0x1007_da10`, registered at `0x101f_c794`):** steps `view_cache` slide animations (`0x101a_4eb8`), calls `input_pointer_proc` (`0x1012_9654`) to drain `tp_queue` (`0x3801_f9d8`), run the gesture processor (`0x1011_d55c`), and push `lv_indev_data_t` into `lv_touch_rb` (`0x3800_4268`) via `0x1008_0cd4`, then posts surface refreshes (`0x101a_3bb0` / `0x101a_4760`).
- **Gesture ops vtable (`0x101b_7d20`, referenced at `0x1015_b13c`):** `gesture_begin` = `0x1011_d8bc`, `gesture_move` = `0x1011_d6e8`, `gesture_end` = `0x1011_d9bc` (commit threshold `0x9b` = 155 px, or `0x64` = 100 px with `r4[0x4e] & 2`; animates via `0x101a_4108` / `0x101a_3e88` / `0x101a_4f98`).
- **Related globals:** `gesture_lock_cnt` (`0x3800_998c`), `input_mgr` array pointer (`0x3801_f528`), `view_manager_ctx` (`0x380c_cc20`), `lv_touch_state` (`0x3800_a388`), `lv_touch_read_cb` (`0x1000_74a0`).
- **Emulator fix:** signature-resolved `ui_vsync_cb_addr` in `FirmwareProfile::detect`; routed `inject_touch_and_pump` through `tp_queue` → `tick_ui_vsync()` → `pump_lvgl_task_handler()`; added `view_surface_signature()` texture refresh and 1.5 s post-touch ~16 ms vsync/LVGL pumping in `emu/src/ui/mod.rs` plus stationary drag deduplication in `emu/src/ui/watch_bezel.rs`.
- **Simulated FitBeing pairing (`simulate_pair`):**
  - OOBE `view_cache` pages: `[157, 75, 80]` = `bind_welcome_view` (`0x9d`), `appguide_view` (`0x4b`), `qrcode_view` (`0x50`, URL `https://app.fitbeing.com/#/code/caB8?mac=...`).
  - `bind_event_cb(1)` (`0x1008_e9f8`) tail-calls `binding_go_success()` (`0x100a_9d38`), pushing `bind_result_view` (`0x4f` / 79, handler `0x1009_7e2d`), which renders a green checkmark + `"Well Done"` when `is_bind_ok_and_connected()` (`0x1009_8c40`: `ble_is_connected()` `0x100f_4fbc` && `bind_state_addr` `0x3800_7bfd` == 2) returns `1`, and arms a `0x2710` (10 s) timer (`0x1009_81b0`).
  - `composite_view_surfaces_rgba` now validates `entry[0x14..0x18]` is a flash `ui_view_entry_t*` (`0x1000_0000..0x1020_0000`), ignoring freed/reused surface headers whose overwritten `entry[0x22]` focus byte previously sorted stale views on top.
  - `bind_result_done()` (`0x1009_8d28`, called by `bind_result_view`'s `0x1008_e278` timer callback) invokes `0x100f_0bc4` + `0x100f_4510` (setting `view 0x3b` = `59` and launching `launcher`). `krono-emu ui` invokes `finish_pair()` after 2 s on `"Well Done"`.
  - During `call_thumb_fn` on Zephyr's idle thread (`0x380c_fa38`, prio `15`), `os_msg_send` (`0x1014_fae4`) boosts to `-1` and restores `15`, tripping `ASSERT(prio <= 14)` in `k_thread_priority_set` (`0x100f_05d4`). Guarding `prio == 15` to tail-call `+0x48` (`b.w 0x1004_1f0c`) restores `idle_thread` cleanly to `15` with zero assertion spam.
- **Physical buttons & crown (`v1.0.6`):**
  - `open_workouts` (`0x100e_0f48`): calls `view_stack_push(0x58, 0x101d_0c70)` → `sport_list_view` (Workouts, view `88`). Wired to the red side button.
  - `open_activity_list` (`0x100d_df5c`): calls `view_stack_push(0x61, 0x101b_04ac)` → `activity_list_view` (Activity, view `97`). Wired to crown click from home (`apps_waterfall_view` `0xd0` overflowed `ui_service`'s stack by 592 B when pushed with `presenter = 0`).
  - `go_home` (`0x100f_4510`): pops back to `dial_ui` (`view 59` / `0x3b`). Wired to crown click when away from home.
  - `activity_card_view` (`0x1008_5f80`) checks `0x0400_0002` (red button) → `0x100d_df5c` and `0x0400_0001` (crown) → `0x100f_4510`. `0x1008_da34` handles power/wake; `0x1010_2588` fans out `0x3800_78e4[1..5]`.
  - **Open glitches noted visually:** `apps_waterfall_view` `0xd0` overflows `ui_service` stack by 592 B when pushed with `presenter = 0`; notification pane closes back to watchface with `[plate_dial]: picture_copy decompress(4) failed` (from firmware software LZ4 `0x1007_75c0`); crown scrolling inside `sport_list_view` triggers `gui_malloc called in thread 0x380cfa38` (from `0x100a_467c` checking `g_gui_thread` `0x3800_a12c`) because `pump_lvgl_task_handler` executes on the idle thread.
- **ROM `cbvprintf` / `snprintf` root-cause fix (`emu/src/rom/mod.rs`):**
  - `snprintf` (`0x100f_7e88`) calls `cbvprintf` (`0x100d_85ce` → ROM slot `0x0000_707c`) with `out = snprintf_out` (`0x1002_8581`, starts with `ldr r2, [r1, #4]; cmp r2, #2` = `[0x4a, 0x68, 0x02, 0x2a]`) and `ctx = { char *cur; int rem; }`.
  - Previously, slot `0x0000_707c` only logged `[ZEPHYR] {msg}` and never wrote to `ctx->cur`, causing every `snprintf` in the firmware to return `""` (blank `sport_list_view` workout names, broken `%02d:%02d` formatting, and failing to load the active custom watchface path).
  - Writing formatted bytes into `ctx->cur` (detecting `snprintf_out` by opcode signature, preserving trailing newlines, and honoring zero-pad/width) immediately fixed **`sport_list_view`** labels (`Outdoor Running`, `Outdoor Walking`, `Trail Running`, `0 → 5,486` white pixels) and loaded the user's real active custom watchface **`Krono_PipBoy3000_01`** from dumped NOR flash (`01:25`, `SAT 26`, `100% HP`, sweeping green radar hand).
- **Real App List via Crown (`open_app_list`, `0x100d_2100`):**
  - Calls `0x100b_ffe0` (`get_applist_mode()`) and `0x100c_efe6(vid, 0x101b_4c44)` with `vid = 0xd0` (`apps_waterfall_view`) when mode `0` or `0x86` (`apps_view`) otherwise — using the real presenter `0x101b_4c44` eliminated the earlier 592 B `ui_service` stack overflow! Verified rendering `Activity`, `Workout`, and `Workout Records` with Q12 squircle icons.
- **Notification detail card & fast-scroll tearing — root cause: DE `PATH_FILL` (`0x4006_c400`):**
  - Disassembling `de_fill` (`0x101f_683e`–`0x101f_68bc` in `v1.0.6`) showed two paths for `HAL_PIXEL_FORMAT_RGB565` (`0x20`): when `dst`, `stride`, and even `w >= 4` are 4-byte aligned it uses `DE_CTL` bit 5 (`color_fill`); otherwise (odd `w` like `429`/`439` px during notification scroll, or 2-byte-aligned card body addresses like `0x2ff9_adae`) it submits **`cmd->type = 7` (`PATH_FILL` / `WB_FILL`)** via:
    - `0x4006_c410` = `dst_addr`
    - `0x4006_c414` = `dst_stride` (bytes)
    - `0x4006_c438` = RGB565 LE fill color (`0x0000` black clear, `0x18c3` `#181818` card body, `0x2061` dark-red alert card)
    - `0x4006_c404` = `(h << 16) | w` (1-based exact pixel dimensions)
    - `0x4006_c400` = `0x8003_0010` (bit 31 = START; status bit 7 = W1C `0x80`, raises DE IRQ 49)
  - Emulating `0x4006_c400` (`execute_de_fill` in `emu/src/cpu/display.rs`, `de_fill_trigger` in `emu/src/mmio.rs`, flushed ahead of `de_wb_trigger` and `sdma2_trigger` with `de_irq_pending` prioritized over `sdma2_irq_pending` in `emu/src/cpu/hooks.rs`) simultaneously fixed:
    1. **Notification detail card black middle band (`y=145..298`)** — now solidly filled `#181818` (`detail_band_gray = 31,685` px).
    2. **Fast-scroll diagonal tearing & ghost cards** — previously `0x2ff8_8000` was never cleared between alternating `429 px` (`st=858`) and `439 px` (`st=878`) scroll bands, causing `-10 px/row` diagonal streaks and overlapping stale cards; now `gutter_nonblack = 0` and both scroll frames are pixel-clean.
    3. **Workout pill card backgrounds** in `sport_list_view` (`03_red_btn_workouts.png`).
  - Added regression test `real_firmware_de_fill_renders_notification_cards_without_tearing` (**36/36 tests passing**, 2 ignored).
  - Also fixed `execute_sdma2` to copy 2D rows bottom-to-top when `dst_cpu > src_cpu` (overlap-safe) and fill solid rectangles with the full 32-bit pattern at `0x4007_8d00` rather than only byte 0.
- **Crown scrolling root cause (`v1.0.6` `indev_encoder_proc` @ `0x1002_385e`–`0x1002_3878`):**
  - `lvgl_encoder_read_cb` (`0x1001_1d64`) drains `lv_crown_rb` (`0x3800_18e8`), and `indev_encoder_proc` sends `LV_EVENT_KEY` (`0xd`) to `indev->group`'s focused object (`0x1002_3874`) — **but** at `0x1002_385e`–`0x1002_386e`, it checks `data->state == 1` (`LV_INDEV_STATE_PRESSED`) and **overwrites `data->enc_diff` with `0` when `pressed == false`!**
  - Furthermore, encoder handlers accumulate `enc_diff` against thresholds of `1` (`sport_list_view` `0x1014_448c`), `8` (`apps_waterfall_view` `0x1011_798c`), or `10` (`lvgl_encoder_scroll_cb` `0x1014_4a00`).
  - Updated `watch_bezel.rs` and `harness.rs` to send `pressed: true` with `±8..24` detent magnitude (and include `crown_rect` in scroll-wheel hover detection), plus same-sign coalescing (`±48`) in `worker.rs`. Added `real_firmware_crown_scrolls_apps_waterfall_and_sport_list` (`app_diff = 45,646` px, `sport_diff = 64,627` px, green focus ring moves onto `Outdoor Walking`).
  - **Follow-up resolved — `apps_view` (`0x86`) icons on scroll:** unemulated Actions Mask ROM slot **`0x0000_70cc`** (`sw_transform_area_get_bound`, 14-arg wrapper at `0x100b_2bac`, called from `0x1013_d852` / `0x1013_db9a` / `0x1013_dc20`) returned `0` without writing `*out_x1, *out_y1, *out_x2, *out_y2`, leaving stack garbage in the transformed icon bounding boxes (causing squashed `43/83/61 px` ovals on scroll step 1 and empty intersections `gpx=0` on step 2+). Implemented `sw_transform_area_get_bound` in `emu/src/rom/gfx.rs`; scrolled `apps_view` now renders crisp curved waterfall icons for `Workout`, `Workout Records`, and `Steps` (`green_px = 12,326`).
  - **Topmost view gating & measured post-fix latency:** added `EmulatorSession::topmost_view_id()` reading `ui_view_entry_t + 0x10` directly from flash (`59` watchface, `67` notifications, `88` `sport_list_view`, `134` `apps_view`, `55` activity, `51` suggestions) and gated `tick_watchface()` directly inside `emu/src/cpu/mod.rs`:
    - Boot: **`6.77 s` (`169.1M` steps, `16.17 MIPS`)**
    - `view 59` watchface: `top_vid = Some(59)`, `tick_watchface ok=true took=735.12 ms` (full `Krono_PipBoy3000_01` custom dial redraw)
    - `apps_view` (`134`): `tick_watchface ok=false took=0.00 ms` (was `~778 ms`)
    - `sport_list_view` (`88`): `tick_watchface ok=false took=0.00 ms` (was `~778 ms`)
    - `notifications` (`67`): `tick_watchface ok=false took=0.00 ms` (was `~752 ms`)
  - **Updated `gui_notif.script` verification:** verified `233,35 -> 233,410` opens `view 67` notifications (`diff=134,985 px`), `233,180 -> 233,340` scrolls up inside `view 67` revealing the top card (`...ammad reza...`) above `WhatsApp`, and `233,340 -> 233,120` dismisses back to `view 59`. Zero `decompress`, `invalid pixel format`, or `gui_thread_check` warnings observed during the full 4-screen run (`WARNS (0): []`).
- **Native acceleration of `sw_lz4` (`0x1007_75c0`) & `sw_memcpy` (`0x1009_1a64`):**
  - Display & PC profiling on `view 59` showed `DE` = `0.2 ms`, `SDMA2` = `0.0 ms`, `tick_fn` = `4.0 ms`, and `pump_lvgl_task_handler()` = `365–735 ms` (`5.33M` steps) — **96% of all sampled blocks** were inside firmware software `LZ4_decompress_safe` (`0x1007_75c0`, 134/200 samples = **67%**) and unaligned `memcpy` (`0x1009_1a64`, 58/200 = **29%**, note: returns `dst + len` in `r0`!).
  - Signature-resolved both in `FirmwareProfile::detect` and hooked them with exact-address `add_code_hook` (reusing `crate::rom::lz4_decompress_block`, falling back to Thumb-2 code on any error/overlap). Result: `view 59` `tick_watchface(1000)` dropped **`735 ms` → `86.9 ms`** (`d_steps: 5,325,312 → 465,470`, **8.5× faster**, **11.4× fewer instructions**!), visually identical `Krono_PipBoy3000_01` (`closed_back_59.png`, `05:30`, `WARNS=[]`).
- **`EmuWorker` touch coalescing bug & end-to-end verification:**
  - `EmuCmd::Touch` previously overwrote the *first* `pressed: true` sample when a swipe queued faster than a `tick_ui_vsync()` (~40 ms), collapsing fast swipes into stationary taps at the endpoint (explaining why `gui_notif.script` failed to pull down `view 67` in the desktop UI!). Fixed in `emu/src/ui/worker.rs` to preserve the touch-down anchor and points spaced `>= 32 px` apart.
  - Updated `emu_mips` in `worker.rs` to use `session.hook_total_steps()` (includes `call_thumb_fn`) over a 1.0 s window.
  - Added `worker_end_to_end_crown_notif_and_fps` verifying the **full** round-trip on the real `krono-emu-core` worker thread: boot **`6.98 s`** (`view 59`, `7.6 MIPS`, `3.9 FB/s`) → `apps_view` (`134`) crown scroll **`diff=36,136` px / `green_px=12,326`** (`4.4 MIPS`, `1.0 FB/s`) → `sport_list_view` (`88`) crown scroll **`diff=60,208` px** (`3.7 MIPS`, `1.2 FB/s`) → `CrownButton` home (**`top_vid=Some(59)`**, `7.26 s`, `8.2 MIPS`; `go_home` `0x100f_4510` tears down `sport_list_view` and rebuilds the 3-view launcher carousel, `57.2M` steps) → `notifications` (`67`) swipe open **`diff=135,634` px** (`4.3 MIPS`, **`6.8 FB/s`**) → swipe-up close (**`top_vid=Some(59)`**, **`0.23 s`**, zero `decompress`/`invalid pixel format` warnings).
  - Also fixed `worker.rs` to drain queued input **before** calling `step_n(60_000)` (prevents idle-wake latency), exposed `topmost_view_id` on `UiSnapshot`, and derived `CrownButton` open/home toggle from real `topmost_view_id() == Some(59)`.
  - Hot-PC profiling of `apps_view` `scroll1` (`148.8 ms`, `4,096` samples) showed pure distributed LVGL layout/style lookup code (`0x100f_3200`: 555, `0x100e_f700`: 444, `0x1006_8600`: 417, `0x100f_3100`: 281 — `_lv_obj_style_get_prop_core`, word-aligned `memcpy` `0x1008_58e0` was not in the top 12). Hot-PC profiling of `go_home` (`57.2M` steps) showed normal LVGL teardown/carousel rebuild + Zephyr `k_mutex_unlock` (`0x100f_7800`).
- **Multi-engine parallel `ATS3085S` SoC architecture (`bus.rs`, `engines.rs`):**
  - `emu/src/cpu/bus.rs`: `SharedBus` allocates 4 KiB-aligned SRAM (`2 MiB` @ `0x2ff0_0000`) and PSRAM (`8 MiB` @ `0x3800_0000`) mapped zero-copy into Unicorn via `uc.mem_map_ptr` (dropped strictly **after** `uc`), plus read-only Flash/NOR snapshots.
  - `emu/src/cpu/engines.rs`:
    - `GpuEngine` (`krono-gpu-de` OS thread): executes `DE`, `PATH_FILL` (`0x4006_c400`), and `SDMA2` asynchronously in parallel with the Cortex-M4F as soon as MMIO triggers fire, synchronizing via `wait_idle()` (`Acquire`/`Release` `Condvar` fence) right before IRQ 49 / IRQ 39 delivery and `read_framebuffer_rgba` (unified via `MemBus` trait in `emu/src/cpu/display.rs`, zero duplicated pixel math).
    - `BtEngine` (`krono-bt-cpu` OS thread): owns asynchronous BTC reset-release mailbox IRQs (`IRQ 56/50`). Shows `bt_ready=false, bt_acks=0` honestly when `v1.0.6` takes the skipped `bt_ipc_sem_wait` boot path (no BLE RF radio / Classic BT audio DSP emulated yet).
  - Verified full 4-thread round-trip (`main` UI + `krono-emu-core` M4F + `krono-gpu-de` + `krono-bt-cpu`): **`gpu_jobs = 10,054`** completed asynchronously across boot, `apps_view` (`diff=36,136`, `green_px=12,326`), `sport_list_view` (`diff=60,208`), `CrownButton` home (`top_vid=Some(59)`), `notifications` open (`diff=136,758`, `6.9 FB/s`), and swipe-up close (`top_vid=Some(59)`).
  - Desktop UI status line now reports live `Engines: M4F + GPU/DE (N jobs) + BT (ready/idle, A acks) · view V`.
- **Unicorn `timeout = 0` speedup & real performance ceiling:**
  - Passing non-zero `timeout = 8_000_000` to `uc.emu_start` inside `call_thumb_fn` incurred Unicorn's per-call watchdog thread (`pthread_create`/`pthread_join`) overhead on every single IRQ restart (`367–475` calls per `apps_view` scroll!). Changing `timeout` to **`0`** (bounded by `total_budget` + `exc_iters`) yielded:
    - `ui_vsync_cb` (`0x1007_da10`, 13 `emu_start` calls): **`2.1 ms` → `0.6 ms` (3.5× faster)**
    - `lvgl_task_handler` idle: **`0.2 ms` → `0.1 ms` (2× faster)**
    - `apps_view` `scroll1` (367 calls): **`152.8 ms` → `124.0 ms`** (`7.4 → 9.2 MIPS`)
    - `sport_list_view`: **`3.6 → 6.3 MIPS`** (`1.2 → 2.0 FB/s`)
    - `go_home`: **`7.38 s` → `6.11 s`** (`8.1 → 10.7 MIPS`)
    - `notif_closed`: **`0.28 s` → `0.05 s` (5.6× faster)**
  - Raw micro-benchmarks on this host: `657–679 MIPS` unhooked (`541 MIPS` with global `add_block_hook` on a 1-block load loop). On real `v1.0.6` LVGL (`apps_view` `scroll1`: `124.0 ms`, `emu=123.5 ms`, `exc=0.0 ms`, `pc_hits` bypass saved only `3.9 ms`), **`432,835` short basic blocks (`2.6` insns/block) cost `281 ns/block`** inside Unicorn's TCG lookup/softmmu dispatch — meaning **~6–11 MIPS interactive** is the practical ceiling of unmodified ARMv7-M firmware running inside Unicorn without rewriting/translating the emulator backend (e.g. static recompilation or a faster native ARMv7-M JIT).
- **Phase 1 pure-Rust static recompilation (`emu/src/cpu/recomp.rs`):**
  - Lifted `lv_obj_get_style_prop` (`0x100f_3174`), `lv_style_get_prop` (`0x100e_f732`), `lv_style_get_prop_flags` (`0x1006_5614`), and `lv_style_prop_get_default` (`0x100d_c3b0`) directly into Rust over zero-copy `SharedBus`, signature-resolved in `FirmwareProfile::detect` and verified differentially against Unicorn (`recomp_style_lookup_matches_unicorn_and_bench`).
  - `apps_view` scroll: **`141.6 ms` → `112.7 ms`** (`1,135,316` → `824,087` Unicorn steps, **1.26× faster**); `worker_end_to_end_crown_notif_and_fps`: `watchface` **`0.9 → 3.0 FB/s`** (`153M → 141.7M` boot steps), `apps_view` **`1.0 → 1.9 FB/s`**, `go_home` `6.11 → 6.03 s`.
  - Post-lift top hot PC buckets during `apps_view` scroll (`[RECOMP-TOP-APPS]`): `0x1013b800` (1216, LVGL rect/area draw), `0x100c9e00`/`0x100c9f00`/`0x100c9d00` (840, widget helpers), `0x1005c300` (392), `0x100d3800` (272, UTF-8 text wrap), `0x100eb600` (216, layout size), `0x100cd000` (192, corner mask), `0x2ff60900`/`0x2ff61800` (360, `.ramfunc`).
  - Binary `.text` spans `0x1000_0000..0x101b_ffff` (~1.75 MiB), followed by `.rodata`/strings (`0x101c_0000..0x101f_ffff`, 71–99% printable ASCII).
- **Phase 2 pure-Rust Thumb-2 → Rust AOT static recompiler (`emu/src/recomp/{cpu,thumb,emit,runtime}.rs`):**
  - Zero new dependencies and zero copyrighted firmware bytes committed to git; compiles discovered CFGs via `rustc --crate-type=cdylib` into 4 KiB-paged native functions loaded via `dlopen`, operating directly over zero-copy `SharedBus` (`sram`/`psram`/`flash`/`nor`).
  - Decoder handles Thumb-16 + Thumb-32 including `IT` blocks (preserving 32-bit `S` flag updates inside `IT`, e.g. `subs.w r1, r1, #0x20` @ `0x100f_82aa` inside `ittt hs`), `tbb`/`tbh` (bounded by preceding `cmp rm, #N`), `ldrd`/`strd`, `ldm`/`stm`/`push`/`pop`, `ldrex`/`strex`/`lda`/`stl`, `rbit`/`clz`/`rev`, `ubfx`/`sbfx`/`bfi`/`bfc`, `mrs`/`msr`/`cps`, `nop.w`, and `dsb`/`dmb`/`isb`.
  - Verified **`0` undecoded fallthroughs** across **`396` real `v1.0.6` functions / `16,593` insns**.
  - Micro-benchmark (`lv_style_prop_get_default` `TBB`, 20K calls): Rust AOT **`0.294 ms` (`834.2 MIPS`)** vs Unicorn `98.42 ms` (**`334.8×` faster**).
  - Live hybrid watch benchmark (`libkrono_aot_v106_traced_v2_242aaf9b.so`, **2,575 funcs / 51,741 insns**):
    - `apps_view` `scroll`: **`834,332` insns in `4.4 ms` (`189.6 MIPS`, `71.7%` native)** vs Unicorn `329,302` insns in `60.5 ms` (`5.4 MIPS`); total **`141.6 → 107.7 → 65.8 ms`** (`diff=53,761 px`, `green_on=10,598 px`).
    - `go_home`: **`16,029,826` insns in `89.4 ms` (`179.3 MIPS`, `29.9%` native)** vs Unicorn `37,498,906` insns in `4,281.3 ms` (`8.8 MIPS`); total **`7,380 → 6,030 → 4,408.8 ms`** (`top_vid=Some(59)`).
  - Remaining Unicorn fallback hot spots: `0x10059f4c` (`isb sy` IRQ exit trampoline), `0x2ff615d6` (`.ramfunc`), `0x10169dca` (`vpush {d8}` FPU), and `0x100a91cc..0x100a9210` / `0x101410a6` / `0x1013fce8` / `0x1019a7a4` (`go_home` carousel rebuild). Expanding the traced AOT entry set to include those PCs + `.ramfunc` pushes `apps_scroll` toward **~6 ms (>160 FB/s)** and `go_home` toward **~300 ms**.
- **Phase 3 full Flash + `.ramfunc` AOT (`libkrono_aot_v106_full.so`, 15,892 funcs / 164,586 insns, 20 MB):**
  - Fixed `discover_cfg_multi` (Flash XIP + live SRAM `.ramfunc`), cold `resolve_ro_slow`, `ldr pc` (`0x100e_c85c`, `0x100f_4996`), and `msr`/`cps` leaders (`0x1005_9f4c`, `0x2ff6_15d6` both eliminated!).
  - Wired `enable_aot_cached()` into `EmuWorker` (loads in `5 ms` when present, `KRONO_NO_AOT=1` disables, clean Unicorn fallback when absent) and UI status (`Engines: M4F/AOT + GPU/DE + BT`).
  - Live hybrid watch (`aot_hybrid_runs_real_watch_apps_and_go_home`):
    - `apps_view` `scroll`: **`1,071,356` insns in `6.3 ms` (`170.1 MIPS`, `85.3%` native)** vs Unicorn `184,391` insns in `36.5 ms` (`5.1 MIPS`); total **`141.6 → 108.0 → 65.8 → 43.6 ms`** (**`3.25×` faster**, `diff=53,761 px`, `green_on=10,598 px`).
    - `go_home`: **`49,805,545` insns in `257.6 ms` (`193.3 MIPS`, `73.6%` native)** vs Unicorn `17,877,318` insns in `2,246.4 ms` (`8.0 MIPS`); total **`7,380 → 6,030 → 4,409 → 2,546.8 ms`** (**`2.90×` faster**, `top_vid=Some(59)`).
  - Full 4-thread `EmuWorker` (`worker_end_to_end_crown_notif_and_fps`, `aot=true`): `boot=7.91s`, `watchface` `2.9 FB/s`, `sport_list_view` `6.8 MIPS / 1.9 FB/s`, `CrownButton(home)` **`3.07 s` (`22.1 MIPS`)**, `notif_closed` **`0.00 s`**, `gpu_jobs=10,186`.
- **FPS & performance root causes:**
  - Worker instrumentation revealed **`tick_watchface()` (`plate_dial_tick` + `pump_lvgl_task_handler`) was blocking `krono-emu-core` for `250–778 ms` every second** even when `apps_waterfall_view` / `sport_list_view` was in the foreground (because `carousel_state()` still reports `view 59` underneath pushed stack views!). Gating `tick_watchface()` on `!crown_app_list_open && !vsync_active && !has_pending_input` eliminated those 778 ms UI freezes.
  - Replaced global per-instruction `add_code_hook(0, u64::MAX)` with exact-address profile hooks (`gui_thread_check` @ `0x100a_4682`, `bind_is_bound`, `ble_is_connected`, etc.) + `ROM`/`SPINOR` range hooks + a single `add_block_hook(0, u64::MAX)` (raised `CPU_SPIN_THRESHOLD` to `4_000_000` so the 1-block NOR checksum loop at `0x100f_0e44` never false-trips), batched non-overlapping `SDMA2` 2D copies into single `mem_read`/`mem_write` calls, switched `decode_rgb565_to_rgba` to integer circle bounds + bit-shift expansion, skipped `poll_counts.retain` when empty, throttled `top_reads`/`top_writes`/`flash` snapshot cloning to 250 ms, skipped `sleep(1ms)` while input is queued, and added live **`MIPS | FB/s`** display to the UI status line.
  - Note: testing zero-hook `uc.emu_stop()` inside `mmio_map` write caused `INSN_INVALID @ 0x00000000` (Unicorn re-executes the trapping `STR` and corrupts `BASEPRI`/exception boundaries), so `add_block_hook` is the safe fast path.
- **`finish_pair()` landing on `Suggestions` (`view 51`) — fixed:**
  - Right after `bind_result_done()`, `view 59` (`0x381a_1100`, `196,458` non-zero pixels) has a cleared transition header (`ep = 0`, `rect = (0,0)-(0,0)`) while `view 55` (`+466`) and `view 51` (`-466`) are explicitly offscreen. `composite_view_surfaces_rgba` now falls back to that active center surface before `psram_fb_addr` (`0x382d_f340`), landing directly on **`Krono_PipBoy3000_01` (`view 59`, `18,027` green px)**!
- **`gui_thread_check` (`0x100a_4682`) & `format_cbvprintf` `%*`:**
  - Signature-resolved `gui_thread_check_addr` (`0x100a_4682`) in `FirmwareProfile::detect` to skip the false-positive `"%s called in thread 0x380cfa38"` warning during synchronous `call_thumb_fn` on Zephyr's idle thread (asserted `0` warnings in tests).
  - Added dynamic `*` width/precision argument consumption in `emu/src/rom/mod.rs` `format_cbvprintf`.
- **GUI harness note:** on KDE Wayland (`wayland-1`), when the window is occluded/screen-blanked, `eframe` pauses after frame 0–1 (no `wl_surface.frame` callbacks). This explains the intermittent `timeout` hang on scripted GUI runs (`gui_notif`, `gui_crown_verify2`). Updated `emu/tests/gui_notif.script` swipe coordinates (`233 35 -> 233 410`).
