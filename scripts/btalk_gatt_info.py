#!/usr/bin/env python3
"""Read-only BLE GATT inspector for Zeblaze Btalk 3 GPS (F4:4E:FD:A2:F2:6F) via BlueZ D-Bus."""

import re
import subprocess
import sys
import time

MAC = sys.argv[1] if len(sys.argv) > 1 else "F4:4E:FD:A2:F2:6F"
DEV_PATH = f"/org/bluez/hci0/dev_{MAC.replace(':', '_')}"


def run(cmd: list[str], timeout: int = 15) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)


def main() -> None:
    print(f"Connecting LE to {MAC}...")
    run(["bluetoothctl", "le.connect", MAC], timeout=15)
    time.sleep(2)
    try:
        tree = run(["busctl", "tree", "org.bluez"]).stdout
        paths = re.findall(rf"{re.escape(DEV_PATH)}/service\S+", tree)
        print(f"Found {len(paths)} GATT objects:")
        for path in paths:
            rel = path.split(f"{DEV_PATH}/", 1)[1]
            if "/desc" in path:
                iface, props = "org.bluez.GattDescriptor1", ["UUID"]
            elif "/char" in path:
                iface, props = "org.bluez.GattCharacteristic1", ["UUID", "Flags"]
            else:
                iface, props = "org.bluez.GattService1", ["UUID", "Primary"]
            parts = []
            for p in props:
                v = run(["busctl", "get-property", "org.bluez", path, iface, p]).stdout.strip()
                parts.append(f"{p}={v}")
            print(f"  {rel}: " + " | ".join(parts))

        # Read standard read-only characteristics if present
        read_targets = [
            ("2a00", "Device Name"),
            ("2a19", "Battery Level"),
            ("2a24", "Model Number"),
            ("2a29", "Manufacturer"),
            ("2a50", "PnP ID"),
        ]
        print("\nStandard GATT values:")
        for path in paths:
            if "/char" not in path or "/desc" in path:
                continue
            uuid = run(["busctl", "get-property", "org.bluez", path, "org.bluez.GattCharacteristic1", "UUID"]).stdout
            for short, label in read_targets:
                if f"0000{short}-" in uuid.lower():
                    res = run(["busctl", "call", "org.bluez", path, "org.bluez.GattCharacteristic1", "ReadValue", "a{sv}", "0"])
                    out = res.stdout.strip()
                    if out.startswith("ay "):
                        raw = bytes(int(x) for x in out.split()[2:])
                        print(f"  {label} ({short}): hex={raw.hex()} ascii={raw!r}")
    finally:
        print(f"\nDisconnecting {MAC}...")
        run(["bluetoothctl", "disconnect", MAC], timeout=10)


if __name__ == "__main__":
    main()
