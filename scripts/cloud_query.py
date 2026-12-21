#!/usr/bin/env python3
"""FitBeing / Creek cloud endpoint helper (stdlib-only).

Supports verified and documented endpoints for Zeblaze Btalk 3 GPS (4058 / UC6228CI):
- dial-list:            POST /service-parts/v1/dial/listFirmware
- dial-classify:        POST /service-parts/v1/dial/classify/pb/list
- dial-classify-update: POST /service-parts/v1/dial/classify/isUpdate
- dial-pages:           POST /service-parts/v1/dial/pages
- ephemeris:            GET  /service-device/v2/ephemeris/offLineTime?ephemerisType=UC6228CI
- ephemeris-realtime:   GET  /service-device/v2/ephemeris/realTime?ephemerisType=UC6228CI
- config-update-time:   POST /service-device/v2/config/updateTime
- model-color:          POST /service-device/v1/model/color
- manual:               POST /service-device/v1/device/isExistInstructions
- user-info:            GET  /service-user/v1/user/info
- timezones:            POST /service-device/v1/timezone/pages
- weather-search:       GET  /service-device/v1/weather/location/search?keyword=...
- health-activity:      GET  /service-health-data/v1/activity
- health-hr:            GET  /service-health-data/v1/heart-rate
- health-hrv:           GET  /service-health-data/v1/heart-rate-variability
- health-sleep:         GET  /service-health-data/v1/sleep
- health-spo2:          GET  /service-health-data/v1/spo/second
- health-sport:         POST /service-health-data/v1/sport/getSportPage
- health-goal:          GET  /service-health-data/v1/goal
- token-refresh:        POST /service-user/v1/auth/token/refresh
- download:             Download a signed S3 URL (.agnss / dial .zip) to --out
"""

from __future__ import annotations

import argparse
import hashlib
import json
import sys
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

ACTIONS = (
    "dial-list",
    "dial-classify",
    "dial-classify-update",
    "dial-pages",
    "ephemeris",
    "ephemeris-realtime",
    "config-update-time",
    "model-color",
    "manual",
    "user-info",
    "timezones",
    "weather-search",
    "health-activity",
    "health-hr",
    "health-hrv",
    "health-sleep",
    "health-spo2",
    "health-sport",
    "health-goal",
    "token-refresh",
    "download",
)


def call_endpoint(
    base_url: str,
    method: str,
    path: str,
    token: str | None,
    language: str,
    body: dict | None = None,
    timeout: int = 15,
) -> tuple[int, str]:
    headers = {
        "Accept": "application/json",
        "Lang-Code": language,
        "User-Agent": "FitBeing/2.8.15 (Android)",
    }
    if token:
        headers["Authorization"] = token

    data = None
    if body is not None:
        headers["Content-Type"] = "application/json"
        data = json.dumps(body).encode("utf-8")

    url = f"{base_url.rstrip('/')}/{path.lstrip('/')}"
    req = urllib.request.Request(url, data=data, headers=headers, method=method)
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        return resp.status, resp.read().decode("utf-8", errors="replace")


def download_asset(url: str, out_path: Path, timeout: int = 30) -> dict:
    req = urllib.request.Request(url, headers={"User-Agent": "FitBeing/2.8.15 (Android)"})
    with urllib.request.urlopen(req, timeout=timeout) as resp:
        data = resp.read()
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_bytes(data)
    return {
        "saved_to": str(out_path),
        "bytes": len(data),
        "sha256": hashlib.sha256(data).hexdigest(),
    }


def _build_request(args: argparse.Namespace) -> tuple[str, str, dict | None]:
    dial_base = {
        "firmwareId": args.firmware_id,
        "appFrameVersion": "1",
        "firmwareFrameVersion": "1",
        "customerCode": "",
        "snCode": "",
    }
    if args.action == "dial-list":
        return "POST", "/service-parts/v1/dial/listFirmware", dial_base
    if args.action == "dial-classify":
        return "POST", "/service-parts/v1/dial/classify/pb/list", dial_base
    if args.action == "dial-classify-update":
        return (
            "POST",
            "/service-parts/v1/dial/classify/isUpdate",
            {**dial_base, "lastUpdateTime": args.last_update},
        )
    if args.action == "dial-pages":
        return (
            "POST",
            "/service-parts/v1/dial/pages",
            {
                "appFrameVersion": "1",
                "customerCode": "",
                "dialClassifyId": args.classify_id,
                "firmwareFrameVersion": "1",
                "pageNum": args.page,
                "pageSize": args.page_size,
                "snCode": "",
            },
        )
    if args.action == "ephemeris":
        q = urllib.parse.urlencode({"ephemerisType": args.ephemeris_type})
        return "GET", f"/service-device/v2/ephemeris/offLineTime?{q}", None
    if args.action == "ephemeris-realtime":
        q = urllib.parse.urlencode({"ephemerisType": args.ephemeris_type})
        return "GET", f"/service-device/v2/ephemeris/realTime?{q}", None
    if args.action == "config-update-time":
        return (
            "POST",
            "/service-device/v2/config/updateTime",
            {"firmwareId": args.firmware_id, "functionType": args.function_type},
        )
    if args.action == "model-color":
        return (
            "POST",
            "/service-device/v1/model/color",
            {"firmwareId": args.firmware_id, "colorSnCode": args.color_sn},
        )
    if args.action == "manual":
        return (
            "POST",
            "/service-device/v1/device/isExistInstructions",
            {"firmwareIdList": [args.firmware_id]},
        )
    if args.action == "user-info":
        return "GET", "/service-user/v1/user/info", None
    if args.action == "timezones":
        return "POST", "/service-device/v1/timezone/pages", {"pageNo": args.page, "pageSize": args.page_size}
    if args.action == "weather-search":
        q = urllib.parse.urlencode({"keyword": args.keyword})
        return "GET", f"/service-device/v1/weather/location/search?{q}", None
    if args.action == "health-activity":
        return "GET", "/service-health-data/v1/activity", None
    if args.action == "health-hr":
        return "GET", "/service-health-data/v1/heart-rate", None
    if args.action == "health-hrv":
        return "GET", "/service-health-data/v1/heart-rate-variability", None
    if args.action == "health-sleep":
        return "GET", "/service-health-data/v1/sleep", None
    if args.action == "health-spo2":
        return "GET", "/service-health-data/v1/spo/second", None
    if args.action == "health-sport":
        return "POST", "/service-health-data/v1/sport/getSportPage", {"pageNo": args.page, "pageSize": args.page_size}
    if args.action == "health-goal":
        return "GET", "/service-health-data/v1/goal", None
    if args.action == "token-refresh":
        return "POST", "/service-user/v1/auth/token/refresh", {}
    raise ValueError(f"Unhandled action: {args.action}")


def main() -> None:
    parser = argparse.ArgumentParser(description="Query FitBeing cloud endpoints or download signed assets.")
    parser.add_argument("action", choices=ACTIONS, help="Endpoint action to execute")
    parser.add_argument("--base-url", default="https://cloud-ohio.creekcould.com")
    parser.add_argument("--firmware-id", type=int, default=4058)
    parser.add_argument("--ephemeris-type", default="UC6228CI")
    parser.add_argument("--language", default="en")
    parser.add_argument("--token", default=None, help="Raw Authorization session token")
    parser.add_argument("--page", type=int, default=1)
    parser.add_argument("--page-size", type=int, default=10)
    parser.add_argument("--classify-id", type=int, default=0, help="dialClassifyId for dial-pages")
    parser.add_argument("--last-update", default="0", help="lastUpdateTime for dial-classify-update")
    parser.add_argument("--function-type", type=int, default=1, help="functionType for config-update-time")
    parser.add_argument("--color-sn", default="", help="colorSnCode for model-color")
    parser.add_argument("--keyword", default="London", help="Search keyword for weather-search")
    parser.add_argument("--url", help="Signed URL for download action")
    parser.add_argument("--out", help="Destination path for download action")
    parser.add_argument("--dry-run", action="store_true", help="Print request preview without sending")
    args = parser.parse_args()

    if args.action == "download":
        if not args.url or not args.out:
            parser.error("'download' requires --url and --out")
        try:
            print(json.dumps(download_asset(args.url, Path(args.out)), indent=2))
        except Exception as exc:
            print(f"Download failed: {exc}", file=sys.stderr)
            sys.exit(1)
        return

    method, path, body = _build_request(args)
    if args.dry_run:
        print(
            json.dumps(
                {
                    "method": method,
                    "url": f"{args.base_url.rstrip('/')}/{path.lstrip('/')}",
                    "headers": {"Lang-Code": args.language, "Authorization": "<set>" if args.token else "<none>"},
                    "body": body,
                },
                indent=2,
            )
        )
        return

    try:
        status, raw = call_endpoint(args.base_url, method, path, args.token, args.language, body)
        print(f"HTTP {status}  {method} {path}")
        try:
            obj = json.loads(raw)
            if args.action == "user-info" and isinstance(obj.get("data"), dict):
                print(
                    json.dumps(
                        {"code": obj.get("code"), "message": obj.get("message"), "data_keys": sorted(obj["data"].keys())},
                        indent=2,
                    )
                )
            elif args.action == "dial-list" and isinstance(obj.get("data"), list):
                items = [
                    {"id": x.get("id"), "name": x.get("name"), "size": x.get("packageSize"), "url": x.get("packageUrl")}
                    for x in obj["data"][:15]
                ]
                print(json.dumps({"code": obj.get("code"), "total": len(obj["data"]), "sample": items}, indent=2, ensure_ascii=False))
            else:
                print(json.dumps(obj, indent=2, ensure_ascii=False))
        except json.JSONDecodeError:
            print(raw)
    except urllib.error.HTTPError as exc:
        print(f"HTTP {exc.code} {exc.reason}", file=sys.stderr)
        sys.exit(1)
    except Exception as exc:
        print(f"Request failed: {exc}", file=sys.stderr)
        sys.exit(1)


if __name__ == "__main__":
    main()
