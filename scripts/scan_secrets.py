#!/usr/bin/env python3
"""Fail if a tracked file contains a secret-shaped value.

Scans `git ls-files` only. Local `.env` and `data/vault/` are ignored by git
and are not a pass. The rules cover connection URLs with a password, `sk-`
keys, PEM private keys, Vault token/unseal material, non-empty Turnkey client
ids, and password literals.
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]

# Ephemeral testcontainer defaults, and this file (it contains the patterns).
ALLOW = {
    "packages/test-utils/src/db.rs",
    "scripts/scan_secrets.py",
}

URL = re.compile(r"[a-z][a-z0-9+.-]*://[^/\s:@]+:[^/\s@]+@")
SK = re.compile(r"\bsk-[A-Za-z0-9]{8,}\b")
PEM = re.compile(r"-----BEGIN [A-Z ]*PRIVATE KEY-----")
VAULT_TOKEN = re.compile(r"\bhvs\.[A-Za-z0-9]{8,}\b")
TURNKEY = re.compile(
    r"NEXT_PUBLIC_(ORGANIZATION_ID|AUTH_PROXY_CONFIG_ID|WALLETCONNECT_PROJECT_ID)\s*=\s*\"([^\"]+)\""
)
ASSIGN = re.compile(
    r"(?i)\b(password|passwd|secret|secret_id|root_token|unseal_keys_b64|api_key)\b\s*[:=]\s*(.+)$"
)


def looks_like_secret(raw: str) -> bool:
    value = raw.strip().rstrip(",;")
    if value.startswith(("//", "#")):
        return False
    quoted = False
    if len(value) >= 2 and value[0] == value[-1] and value[0] in {'"', "'"}:
        value = value[1:-1]
        quoted = True
    if value.startswith(("$", "env::", "std::", "&", "process.env", "unwrap", "<")):
        return False
    if value in {"", "true", "false", "null", "none", "present", "String", "SecretStr"}:
        return False
    if re.fullmatch(r"password", value, re.IGNORECASE):
        return True
    if quoted and value:
        return True
    return re.fullmatch(r"[A-Za-z0-9+/_.:-]{12,}", value) is not None


def tracked_files() -> list[str]:
    out = subprocess.check_output(["git", "ls-files", "-z"], cwd=ROOT)
    return [name.decode() for name in out.split(b"\0") if name and not name.decode().startswith("data/vault/")]


def main() -> int:
    failures: list[str] = []
    for name in tracked_files():
        if name in ALLOW:
            continue
        path = ROOT / name
        if not path.is_file():
            continue
        try:
            text = path.read_text(encoding="utf-8")
        except UnicodeDecodeError:
            continue
        for number, line in enumerate(text.splitlines(), start=1):
            reasons = []
            if URL.search(line):
                reasons.append("url-with-password")
            if SK.search(line):
                reasons.append("sk-key")
            if PEM.search(line):
                reasons.append("private-key")
            if VAULT_TOKEN.search(line):
                reasons.append("vault-token")
            if TURNKEY.search(line):
                reasons.append("turnkey-id")
            assign = ASSIGN.search(line)
            if assign and looks_like_secret(assign.group(2)):
                reasons.append(assign.group(1).lower())
            if reasons:
                failures.append(f"{name}:{number}: {', '.join(reasons)}")
    if failures:
        print("secret scan failed:", file=sys.stderr)
        for failure in failures:
            print(failure, file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
