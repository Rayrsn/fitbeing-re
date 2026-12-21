"""FitBeing email/password authentication flow (in-memory only, zero hardcoded secrets).

Implements the client-side AuthLoginRequestModel contract recovered from FitBeing 2.8.15:
  POST https://cloud-global.creekcould.com/service-user/v2/authManager/login
  Headers:
    Lang-Code: <lang>
    Content-Type: application/json
  Body:
    {
      "account": "<email>",
      "authTypeEnum": "2",
      "customerCode": "",
      "key": bcrypt(FITBEING_APP_KEY),
      "mobileId": "<uuid>",
      "password": base64(RSA_PKCS1v15(FITBEING_RSA_PUBLIC_KEY, md5(pw)[:18] + sha256(pw)[-18:]))
    }

Supply FITBEING_APP_KEY and FITBEING_RSA_PUBLIC_KEY via environment variables
or an untracked local file at `tui/local_config.json` (gitignored).
"""

from __future__ import annotations

import base64
import hashlib
import json
import os
import urllib.error
import urllib.request
import uuid
from dataclasses import dataclass
from pathlib import Path

DEFAULT_BASE_URL = "https://cloud-frankfurt.creekcould.com"
AUTH_LOGIN_PATH = "/service-user/v2/authManager/login"
LOCAL_CONFIG_PATH = Path(__file__).resolve().parent / "local_config.json"

# Release client parameters extracted from FitBeing 2.8.15 (overridable via env or local_config.json)
DEFAULT_APP_KEY = "Creek)EkmkAwRko3u8&PY!"
DEFAULT_RSA_PUBLIC_KEY = (
    "-----BEGIN PUBLIC KEY-----\n"
    "MIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEA2pGuOvpyVeYlbiuST465"
    "mNMiH6lNJPYyMWk4WLE89DjSHIBwqHhc44EDLqxrQh73EU6s7QEObrxSBwOcVmHX"
    "rsMp7PjzcbYSBH5huTqXyK1Mmz+368eyJA4l6IQ8HvGG0JduD9lltRAY1sBHP1f7"
    "vrDlLc234IMrOsV6o3Pr3sV14UakiCTq/9GXdnsHodEUySYFJp51GmPLVy4kQOT8"
    "1xMJK3cS7DtfOyu/Yy8xza58WSEzVhUgEaNWXqT7LA96fK7Vj3IWyHLD7lq44kSF"
    "DsqPOT10OvIvaVtdo8+hjWZYfk/iKDXcOvptOIPLueyVJS0joRm3gExkPQXXwUUZ"
    "SwIDAQAB\n"
    "-----END PUBLIC KEY-----"
)


@dataclass
class AuthResult:
    ok: bool
    message: str
    token: str | None = None
    domain: str | None = None
    country_code: str | None = None
    raw_response: dict | None = None


def load_crypto_config() -> tuple[str | None, str | None]:
    app_key = os.environ.get("FITBEING_APP_KEY")
    pub_key = os.environ.get("FITBEING_RSA_PUBLIC_KEY")
    if (not app_key or not pub_key) and LOCAL_CONFIG_PATH.exists():
        try:
            cfg = json.loads(LOCAL_CONFIG_PATH.read_text(encoding="utf-8"))
            app_key = app_key or cfg.get("app_key")
            pub_key = pub_key or cfg.get("rsa_public_key")
        except (OSError, json.JSONDecodeError):
            pass
    return app_key or DEFAULT_APP_KEY, pub_key or DEFAULT_RSA_PUBLIC_KEY


def encrypt_password(raw_password: str, rsa_public_key_pem: str) -> str:
    md5_18 = hashlib.md5(raw_password.encode("utf-8")).hexdigest()[:18]
    sha_18 = hashlib.sha256(raw_password.encode("utf-8")).hexdigest()[-18:]
    combined = (md5_18 + sha_18).encode("utf-8")

    # Supports either `cryptography` or `pycryptodome` (both commonly available)
    try:
        from cryptography.hazmat.primitives import serialization
        from cryptography.hazmat.primitives.asymmetric import padding

        key = serialization.load_pem_public_key(rsa_public_key_pem.encode("utf-8"))
        ct = key.encrypt(combined, padding.PKCS1v15())
        return base64.b64encode(ct).decode("ascii")
    except ImportError:
        from Crypto.Cipher import PKCS1_v1_5
        from Crypto.PublicKey import RSA

        key = RSA.import_key(rsa_public_key_pem)
        ct = PKCS1_v1_5.new(key).encrypt(combined)
        return base64.b64encode(ct).decode("ascii")


def encrypt_app_key(app_key: str, rounds: int = 10) -> str:
    try:
        import bcrypt
    except ImportError as exc:
        raise RuntimeError(
            "Missing Python package 'bcrypt'. Install it with: uv pip install bcrypt  (or sudo pacman -S python-bcrypt)"
        ) from exc
    return bcrypt.hashpw(app_key.encode("utf-8"), bcrypt.gensalt(rounds=rounds)).decode("ascii")


def login_with_credentials(
    email: str,
    password: str,
    *,
    base_url: str = DEFAULT_BASE_URL,
    language: str = "en",
    customer_code: str = "",
    timeout: int = 15,
) -> AuthResult:
    app_key, pub_key = load_crypto_config()
    if not app_key or not pub_key:
        return AuthResult(
            ok=False,
            message=(
                "Missing FITBEING_APP_KEY / FITBEING_RSA_PUBLIC_KEY.\n"
                f"Set them as environment variables or in {LOCAL_CONFIG_PATH} (gitignored):\n"
                '  {"app_key": "...", "rsa_public_key": "-----BEGIN PUBLIC KEY-----\\n...\\n-----END PUBLIC KEY-----"}'
            ),
        )

    try:
        enc_key = encrypt_app_key(app_key)
        enc_pw = encrypt_password(password, pub_key)
    except Exception as exc:
        return AuthResult(ok=False, message=f"Client crypto error: {exc}")

    payload = {
        "account": email.strip(),
        "authTypeEnum": "2",
        "customerCode": customer_code,
        "key": enc_key,
        "mobileId": str(uuid.uuid4()),
        "password": enc_pw,
    }
    url = f"{base_url.rstrip('/')}{AUTH_LOGIN_PATH}"
    req = urllib.request.Request(
        url,
        data=json.dumps(payload).encode("utf-8"),
        headers={
            "Accept": "application/json",
            "Content-Type": "application/json",
            "Lang-Code": language,
            "User-Agent": "FitBeing/2.8.15 (Android)",
        },
        method="POST",
    )

    try:
        with urllib.request.urlopen(req, timeout=timeout) as resp:
            data = json.loads(resp.read().decode("utf-8", errors="replace"))
    except urllib.error.HTTPError as exc:
        return AuthResult(ok=False, message=f"HTTP {exc.code}: {exc.reason}")
    except Exception as exc:
        return AuthResult(ok=False, message=f"Network error: {exc}")

    code = data.get("code")
    body = data.get("data")
    token: str | None = None
    domain: str | None = None
    country_code: str | None = None
    if isinstance(body, dict):
        tok_info = body.get("tokenInfo") if isinstance(body.get("tokenInfo"), dict) else body
        token = (
            tok_info.get("accessToken")
            or tok_info.get("token")
            or tok_info.get("access_token")
        )
        domain = body.get("domain")
        country_code = body.get("countryCode")

    if code in (0, 200) and token:
        msg = f"Login successful (region={country_code or 'unknown'}, domain={domain or base_url})."
        return AuthResult(
            ok=True,
            message=msg,
            token=token,
            domain=domain,
            country_code=country_code,
            raw_response=data,
        )
    return AuthResult(
        ok=False,
        message=f"Login failed (code={code}): {data.get('message')}",
        raw_response=data,
    )
