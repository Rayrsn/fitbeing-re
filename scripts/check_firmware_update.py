#!/usr/bin/env python3
"""Check for FitBeing / Creek Wearable firmware updates via the cloud API.

Verified endpoints:
- App API:  https://cloud-global.creekcould.com/service-device/v1/upgrade
  Requires user session auth (Authorization: Bearer <token>); unauthenticated
  requests return HTTP 200 {"code": 401, "message": "Unauthorized, Please login."}.
- Open SDK: POST https://open.creekcould.com/v1/upgrade
  GET returns "接口不支持此请求方法"; POST without keyId returns
  HTTP 200 {"code": 517, "message": "keyId不能为空"}.

Uses only the Python standard library. Defaults target the Zeblaze Btalk 3 GPS
(BLE deviceId 4058 / 0x0fda, cloud deviceId 4564058).
"""

import argparse
import json
import sys
import urllib.error
import urllib.parse
import urllib.request

DEFAULT_BASE_URL = "https://cloud-global.creekcould.com"
DEFAULT_PATH = "/service-device/v1/upgrade"


def build_request(
    base_url: str,
    path: str,
    firmware_id: int,
    firmware_version: str | None,
    library_version: str | None,
    mac_id: str | None,
    app_name: str,
    app_version: str,
    app_frame_version: str | None,
    phone_model: str,
    phone_system: str,
    recover_flag: int,
    popup_num: int,
    upgrade_type: str | None,
    language: str,
    method: str,
    token: str | None,
    key_id: str | None,
) -> urllib.request.Request:
    # Matches DeviceUpgradeRequestModel.toJson() from FitBeing 2.8.15
    params: dict[str, object] = {
        "appName": app_name,
        "appVersion": app_version,
        "firmwareId": firmware_id,
        "firmwareVersion": firmware_version or "",
        "libraryVersion": library_version or "",
        "macId": mac_id or "",
        "phoneModel": phone_model,
        "phoneSystem": phone_system,
        "recoverFlag": recover_flag,
        "appFrameVersion": app_frame_version or "",
        "popupNum": popup_num,
        "upgradeType": upgrade_type or "",
    }

    # Matches BaseRequest.header from FitBeing 2.8.15
    headers = {
        "Accept": "application/json",
        "Lang-Code": language,
        "User-Agent": f"FitBeing/{app_version} (Android)",
    }
    if token:
        headers["Authorization"] = token if token.startswith("Bearer ") else f"Bearer {token}"
    if key_id:
        headers["keyId"] = key_id

    url = f"{base_url.rstrip('/')}/{path.lstrip('/')}"
    if method == "GET":
        url = f"{url}?{urllib.parse.urlencode(params)}"
        return urllib.request.Request(url, headers=headers, method="GET")

    headers["Content-Type"] = "application/json"
    body = json.dumps(params).encode("utf-8")
    return urllib.request.Request(url, data=body, headers=headers, method="POST")


def main() -> None:
    parser = argparse.ArgumentParser(
        description="Check for firmware updates on the FitBeing/Creek cloud API."
    )
    parser.add_argument(
        "--base-url",
        default=DEFAULT_BASE_URL,
        help=f"Cloud API base URL (default: {DEFAULT_BASE_URL})",
    )
    parser.add_argument(
        "--path",
        default=DEFAULT_PATH,
        help=f"Endpoint path (default: {DEFAULT_PATH}; Open SDK uses /v1/upgrade)",
    )
    parser.add_argument(
        "--firmware-id",
        "--device-id",
        dest="firmware_id",
        type=int,
        default=4058,
        help="Firmware/device ID (default: 4058 for Btalk 3 GPS; cloud model ID: 4564058)",
    )
    parser.add_argument(
        "--version",
        default=None,
        help="Current firmwareVersion string",
    )
    parser.add_argument(
        "--library-version",
        default=None,
        help="SDK/libraryVersion string (optional)",
    )
    parser.add_argument(
        "--mac",
        default=None,
        help="Watch macId string (optional)",
    )
    parser.add_argument(
        "--app-name",
        default="Fitbeing",
        help="appName field (default: Fitbeing)",
    )
    parser.add_argument(
        "--app-version",
        default="2.8.15",
        help="appVersion field (default: 2.8.15)",
    )
    parser.add_argument(
        "--app-frame-version",
        default=None,
        help="appFrameVersion field (optional)",
    )
    parser.add_argument(
        "--phone-model",
        default="Android",
        help="phoneModel field (default: Android)",
    )
    parser.add_argument(
        "--phone-system",
        default="Android",
        help="phoneSystem field (default: Android)",
    )
    parser.add_argument(
        "--recover-flag",
        type=int,
        default=0,
        help="recoverFlag integer (default: 0)",
    )
    parser.add_argument(
        "--popup-num",
        type=int,
        default=0,
        help="popupNum integer (default: 0)",
    )
    parser.add_argument(
        "--upgrade-type",
        default=None,
        help="upgradeType field (optional)",
    )
    parser.add_argument(
        "--language",
        default="en",
        help="Lang-Code header (default: en)",
    )
    parser.add_argument(
        "--method",
        choices=("GET", "POST"),
        default="POST",
        help="HTTP method (BaseRequest default: POST)",
    )
    parser.add_argument(
        "--token",
        default=None,
        help="Authorization session token for /service-device/v1/upgrade",
    )
    parser.add_argument(
        "--key-id",
        default=None,
        help="Creek Open SDK keyId header for open.creekcould.com/v1/upgrade",
    )
    parser.add_argument(
        "--dry-run",
        action="store_true",
        help="Print the request details without sending it",
    )
    parser.add_argument(
        "--timeout",
        type=int,
        default=15,
        help="HTTP timeout in seconds (default: 15)",
    )
    args = parser.parse_args()

    req = build_request(
        base_url=args.base_url,
        path=args.path,
        firmware_id=args.firmware_id,
        firmware_version=args.version,
        library_version=args.library_version,
        mac_id=args.mac,
        app_name=args.app_name,
        app_version=args.app_version,
        app_frame_version=args.app_frame_version,
        phone_model=args.phone_model,
        phone_system=args.phone_system,
        recover_flag=args.recover_flag,
        popup_num=args.popup_num,
        upgrade_type=args.upgrade_type,
        language=args.language,
        method=args.method,
        token=args.token,
        key_id=args.key_id,
    )

    if args.dry_run:
        print(f"{req.get_method()} {req.full_url}")
        for k, v in req.header_items():
            shown = "Bearer ***" if k.lower() == "authorization" else v
            print(f"  {k}: {shown}")
        if req.data:
            print(f"  body: {req.data.decode('utf-8')}")
        return

    try:
        with urllib.request.urlopen(req, timeout=args.timeout) as resp:
            raw = resp.read().decode("utf-8", errors="replace")
            print(f"HTTP {resp.status}")
            try:
                print(json.dumps(json.loads(raw), indent=2, ensure_ascii=False))
            except json.JSONDecodeError:
                print(raw)
    except urllib.error.HTTPError as exc:
        body = exc.read().decode("utf-8", errors="replace")
        print(f"HTTP {exc.code} {exc.reason}", file=sys.stderr)
        if body:
            print(body, file=sys.stderr)
        sys.exit(1)
    except urllib.error.URLError as exc:
        print(f"Request failed: {exc.reason}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
