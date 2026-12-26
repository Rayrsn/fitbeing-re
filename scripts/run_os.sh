#!/usr/bin/env bash
# One-command build -> pack -> verify -> run loop for clean-room `krono-os`.
#
# Usage:
#   ./scripts/run_os.sh                    # launch desktop GUI
#   ./scripts/run_os.sh --dump out.png     # headless boot + capture 466x466 PNG
#   ./scripts/run_os.sh --gdb 12349        # boot with GDB RSP server on port
#   ./scripts/run_os.sh --recomp           # also compile pure-Rust AOT .so module

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="/tmp/opencode"
mkdir -p "$OUT_DIR"

BIN="$OUT_DIR/krono_os.bin"
OTA="$OUT_DIR/krono_os.ota"
EMU="$ROOT/emu/target/release/krono-emu"

if [[ ! -x "$EMU" ]]; then
  echo "Building krono-emu (release)..."
  cargo build --release --manifest-path "$ROOT/emu/Cargo.toml"
fi

echo "Building krono-os (thumbv7em-none-eabihf, release)..."
(cd "$ROOT/os" && cargo build --release)

llvm-objcopy -O binary \
  "$ROOT/os/target/thumbv7em-none-eabihf/release/krono-os" \
  "$BIN"

"$EMU" pack-ota "$BIN" "$OTA" --name krono_os.bin
"$EMU" verify "$OTA"

MODE="${1:-ui}"
case "$MODE" in
  --dump)
    OUT_PNG="${2:-$OUT_DIR/krono_os.png}"
    "$EMU" boot "$OTA" --max-steps 25000000 --dump-fb "$OUT_PNG"
    ;;
  --gdb)
    PORT="${2:-12349}"
    "$EMU" boot "$OTA" --max-steps 25000000 --gdb "$PORT"
    ;;
  --recomp)
    "$EMU" recomp "$OTA" --name libkrono_aot_krono_os
    ;;
  --test)
    KRONO_REQUIRE_CUSTOM_OS=1 cargo test --release --manifest-path "$ROOT/emu/Cargo.toml" custom_os_survives_wfi_idle_and_handles_touch_irq -- --nocapture
    KRONO_REQUIRE_CUSTOM_OS=1 cargo test --release --manifest-path "$ROOT/emu/Cargo.toml" worker_custom_os_touch_buttons_and_crown -- --nocapture
    ;;
  ui|--ui)
    "$EMU" ui "$OTA"
    ;;
  *)
    echo "Unknown mode: $MODE (expected: ui | --dump [png] | --gdb [port] | --recomp | --test)" >&2
    exit 2
    ;;
esac
