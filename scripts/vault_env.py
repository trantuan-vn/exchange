#!/usr/bin/env python3
"""Print shell exports for the host-side migrate. Values go to stdout only as quoted assignments."""

import json
import os
import shlex
import sys
import urllib.error
import urllib.request
from pathlib import Path


def die(message: str) -> None:
    print(message, file=sys.stderr)
    raise SystemExit(1)


def request(url: str, token: str | None = None, payload: dict | None = None) -> dict:
    data = None if payload is None else json.dumps(payload).encode()
    headers = {"Content-Type": "application/json"}
    if token:
        headers["X-Vault-Token"] = token
    req = urllib.request.Request(url, data=data, headers=headers, method="POST" if payload is not None else "GET")
    try:
        with urllib.request.urlopen(req, timeout=5) as response:
            return json.load(response)
    except urllib.error.HTTPError as err:
        die(f"vault request failed status {err.code}")
    except urllib.error.URLError:
        die("vault unavailable")


def main() -> None:
    root = Path(__file__).resolve().parents[1]
    addr = os.environ.get("VAULT_ADDR", "http://127.0.0.1:8200").rstrip("/")
    token_dir = Path(os.environ.get("VAULT_TOKEN_DIR", root / "data" / "vault" / "tokens"))
    try:
        role_id = (token_dir / "migrate.role_id").read_text().strip()
        secret_id = (token_dir / "migrate.secret_id").read_text().strip()
    except OSError:
        die("migrate workload identity is missing")
    if not role_id or not secret_id:
        die("migrate workload identity is missing")

    auth = request(f"{addr}/v1/auth/approle/login", payload={"role_id": role_id, "secret_id": secret_id})
    token = auth.get("auth", {}).get("client_token")
    if not isinstance(token, str) or not token:
        die("vault login rejected")

    def fields(path: str) -> dict:
        body = request(f"{addr}/v1/{path}", token=token)
        data = body.get("data", {}).get("data")
        if not isinstance(data, dict):
            die(f"vault path {path} rejected")
        return data

    postgres = fields("kv/data/cex/infrastructure/postgres")
    clickhouse = fields("kv/data/cex/infrastructure/clickhouse")
    try:
        pg_url = (
            "postgresql://"
            + str(postgres["username"])
            + ":"
            + str(postgres["password"])
            + "@localhost:5433/"
            + str(postgres["database"])
        )
        ch_user = str(clickhouse["username"])
        ch_password = str(clickhouse["password"])
    except KeyError:
        die("vault database fields are incomplete")

    print(f"export PG_URL={shlex.quote(pg_url)}")
    print("export CH_URL=http://localhost:8123")
    print(f"export CH_USER={shlex.quote(ch_user)}")
    print(f"export CH_PASSWORD={shlex.quote(ch_password)}")


if __name__ == "__main__":
    main()
