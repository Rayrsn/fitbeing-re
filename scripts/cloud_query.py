#!/usr/bin/env python3
"""Read-only FitBeing / Creek cloud endpoint helper (stdlib-only).

Supports the verified endpoints for Zeblaze Btalk 3 GPS (4058 / UC6228CI):
- dial-list:    POST /service-parts/v1/dial/listFirmware
- ephemeris:    GET  /service-device/v2/ephemeris/offLineTime?ephemerisType=UC6228CI
- manual:       POST /service-device/v1/device/isExistInstructions
- user-info:    GET  /service-user/v1/user/info
- timezones:    POST /service-device/v1/timezone/pages
"""

from __future__ import annotations

import argparse
import json
import sys
import urllib.error
import urllib.parse
import urllib.request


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


def main() -> None:
    parser = argparse.ArgumentParser(description="Query verified FitBeing read-only cloud endpoints.")
    parser.add_argument(
        "action",
        choices=("dial-list", "ephemeris", "manual", "user-info", "timezones"),
        help="Endpoint to query",
    )
    parser.add_argument("--base-url", default="https://cloud-ohio.creekcould.com")
    parser.add_argument("--firmware-id", type=int, default=4058)
    parser.add_argument("--ephemeris-type", default="UC6228CI")
    parser.add_argument("--language", default="en")
    parser.add_argument("--token", default=None, help="Raw Authorization session token")
    args = parser.parse_args()

    if args.action == "dial-list":
        method, path, body = (
            "POST",
            "/service-parts/v1/dial/listFirmware",
            {
                "firmwareId": args.firmware_id,
                "appFrameVersion": "1",
                "firmwareFrameVersion": "1",
                "customerCode": "",
                "snCode": "",
            },
        )
    elif args.action == "ephemeris":
        q = urllib.parse.urlencode({"ephemerisType": args.ephemeris_type})
        method, path, body = "GET", f"/service-device/v2/ephemeris/offLineTime?{q}", None
    elif args.action == "manual":
        method, path, body = (
            "POST",
            "/service-device/v1/device/isExistInstructions",
            {"firmwareIdList": [args.firmware_id]},
        )
    elif args.action == "user-info":
        method, path, body = "GET", "/service-user/v1/user/info", None
    else:
        method, path, body = "POST", "/service-device/v1/timezone/pages", {"pageNo": 1, "pageSize": 10}

    try:
        status, raw = call_endpoint(args.base_url, method, path, args.token, args.language, body)
        print(f"HTTP {status}  {method} {path}")
        try:
            obj = json.loads(raw)
            if args.action == "user-info" and isinstance(obj.get("data"), dict):
                # Print key names only to avoid dumping personal fields unexpectedly
                print(json.dumps({"code": obj.get("code"), "message": obj.get("message"), "data_keys": sorted(obj["data"].keys())}, indent=2))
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
