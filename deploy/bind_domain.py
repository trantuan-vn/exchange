#!/usr/bin/env python3
"""Publish an existing Cloudflare hostname to a demo or prod cluster.

Uses a remotely managed Cloudflare Tunnel. Public HTTPS terminates on
Cloudflare. cloudflared in the cluster reaches ingress over ClusterIP.
Origin Let's Encrypt certificates and public A records are not used.
Cloudflare access comes from a temporary browser login held by the CLI.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

CF_API = "https://api.cloudflare.com/client/v4"

COMMENT_PREFIX = "exchange-vn"
INGRESS_HTTP = "http://ingress-nginx-controller.ingress-nginx.svc.cluster.local:80"
CLOUDFLARED_IMAGE = "docker.io/cloudflare/cloudflared:2026.12.2"


class BindError(SystemExit):
    pass


def say(msg: str) -> None:
    print(msg, flush=True)


def kubectl(kubeconfig: str, *args: str, input_text: str | None = None) -> str:
    cmd = ["kubectl", "--kubeconfig", kubeconfig, *args]
    return subprocess.check_output(cmd, text=True, input=input_text)


def kubectl_json(kubeconfig: str, *args: str) -> dict:
    return json.loads(kubectl(kubeconfig, *args, "-o", "json"))


def cf_cli(args: argparse.Namespace, *cli_args: str) -> object:
    cmd = [args.cf_bin, "--profile", args.cf_profile, *cli_args]
    proc = subprocess.run(cmd, text=True, capture_output=True)
    if proc.returncode != 0:
        detail = (proc.stderr or proc.stdout or "").strip()
        raise BindError(f"Cloudflare CLI {' '.join(cli_args)} lỗi: {detail}")
    text = (proc.stdout or "").strip()
    if not text:
        return None
    try:
        return json.loads(text)
    except json.JSONDecodeError as exc:
        raise BindError(f"Cloudflare CLI trả về dữ liệu không phải JSON: {text[:200]}") from exc


def as_list(payload: object) -> list[dict]:
    if payload is None:
        return []
    if isinstance(payload, list):
        return [row for row in payload if isinstance(row, dict)]
    if isinstance(payload, dict):
        result = payload.get("result")
        if isinstance(result, list):
            return [row for row in result if isinstance(row, dict)]
        if isinstance(result, dict):
            return [result]
        return [payload]
    raise BindError(f"Cloudflare CLI trả về kiểu dữ liệu lạ: {type(payload).__name__}")


def as_dict(payload: object) -> dict:
    if isinstance(payload, dict):
        result = payload.get("result")
        if isinstance(result, dict):
            return result
        return payload
    raise BindError("Cloudflare CLI không trả về object.")


def list_pages(args: argparse.Namespace, *cli_args: str) -> list[dict]:
    rows: list[dict] = []
    page = 1
    while True:
        chunk = as_list(cf_cli(args, *cli_args, "--page", str(page), "--per-page", "50"))
        rows.extend(chunk)
        if len(chunk) < 50:
            break
        page += 1
    return rows


def list_zones(args: argparse.Namespace) -> list[dict]:
    return list_pages(args, "zones", "list", "--status", "active")


def find_zone(args: argparse.Namespace, host: str) -> dict:
    host = host.rstrip(".").lower()
    labels = host.split(".")
    for i in range(len(labels) - 1):
        candidate = ".".join(labels[i:])
        rows = as_list(cf_cli(args, "zones", "list", "--name", candidate, "--status", "active"))
        if rows:
            return rows[0]
    raise BindError(f"Không thấy zone Cloudflare đang active cho {host}")


def hosts_for(ui_host: str) -> dict[str, str]:
    ui_host = ui_host.rstrip(".").lower()
    return {
        "ui": ui_host,
        "ops": f"ops.{ui_host}",
        "api": f"api.{ui_host}",
        "ws": f"ws.{ui_host}",
    }


def warn_certificate_coverage(zone_name: str, hosts: dict[str, str]) -> None:
    zone_name = zone_name.rstrip(".").lower()
    for host in hosts.values():
        extra = host[: -(len(zone_name) + 1)] if host.endswith("." + zone_name) else ""
        if extra.count(".") >= 1:
            say(
                f"  {host} nằm sâu hơn một cấp so với {zone_name}. "
                "Universal SSL chỉ phủ một cấp subdomain; hostname này cần Advanced Certificate."
            )


def zone_ref(zone: dict) -> str:
    return str(zone.get("id") or zone.get("name"))


def zone_account_id(zone: dict) -> str:
    account_id = str((zone.get("account") or {}).get("id") or "")
    if not account_id:
        raise BindError("Zone không trả account id.")
    return account_id


def wrangler_oauth_token() -> str:
    proc = subprocess.run(
        ["wrangler", "auth", "token", "--json"],
        text=True,
        capture_output=True,
    )
    if proc.returncode != 0:
        return ""
    try:
        payload = json.loads(proc.stdout or "")
    except json.JSONDecodeError:
        return ""
    token = payload.get("token") if isinstance(payload, dict) else ""
    return str(token or "")


def cf_api(token: str, method: str, path: str, query: dict | None = None) -> dict:
    url = CF_API + path
    if query:
        url += "?" + urllib.parse.urlencode(query)
    req = urllib.request.Request(
        url,
        method=method,
        headers={
            "Authorization": f"Bearer {token}",
            "Content-Type": "application/json",
        },
    )
    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            raw = resp.read().decode().strip()
            payload = json.loads(raw) if raw else {"success": True, "result": None}
    except urllib.error.HTTPError as exc:
        detail = exc.read().decode()
        raise BindError(f"Cloudflare {method} {path} lỗi {exc.code}: {detail}") from exc
    if not payload.get("success", False):
        raise BindError(f"Cloudflare {method} {path} thất bại: {payload.get('errors')}")
    return payload


def release_pages_domain(args: argparse.Namespace, hostname: str) -> bool:
    released = False
    projects = as_list(cf_cli(args, "pages", "list"))
    for project in projects:
        name = str(project.get("name") or "")
        if not name:
            continue
        try:
            domains = as_list(cf_cli(args, "pages", "domains", "list", "--project-name", name))
        except BindError:
            continue
        for domain in domains:
            current = str(domain.get("name") or domain.get("domain") or "").rstrip(".").lower()
            if current == hostname:
                say(f"  gỡ Pages custom domain {hostname} khỏi {name}")
                cf_cli(
                    args,
                    "pages",
                    "domains",
                    "delete",
                    hostname,
                    "--project-name",
                    name,
                    "--force",
                )
                released = True
    return released


def release_worker_domain(zone: dict, hostname: str) -> bool:
    token = wrangler_oauth_token()
    if not token:
        return False
    account_id = zone_account_id(zone)
    payload = cf_api(
        token,
        "GET",
        f"/accounts/{account_id}/workers/domains",
        query={"hostname": hostname},
    )
    released = False
    for row in payload.get("result") or []:
        if str(row.get("hostname") or "").rstrip(".").lower() != hostname:
            continue
        domain_id = str(row.get("id") or "")
        service = str(row.get("service") or "")
        if not domain_id:
            continue
        say(f"  gỡ Worker custom domain {hostname} khỏi {service}")
        cf_api(token, "DELETE", f"/accounts/{account_id}/workers/domains/{domain_id}")
        released = True
    return released


def release_hostname(args: argparse.Namespace, zone: dict, hostname: str) -> None:
    hostname = hostname.rstrip(".").lower()
    released = release_pages_domain(args, hostname)
    try:
        released = release_worker_domain(zone, hostname) or released
    except BindError as exc:
        say(f"  chưa gỡ được Worker custom domain {hostname}: {exc}")
    if not released:
        raise BindError(
            f"{hostname} đang bị Cloudflare giữ bản ghi DNS chỉ đọc. "
            "Gỡ Custom Domain của Worker hoặc Pages trên hostname này rồi chạy lại."
        )


def delete_dns_record(args: argparse.Namespace, zone: dict, row: dict) -> None:
    hostname = str(row.get("name") or "").rstrip(".").lower()
    try:
        cf_cli(args, "dns", "records", "delete", str(row["id"]), "--zone", zone_ref(zone), "--force")
    except BindError as exc:
        detail = str(exc)
        if "1043" not in detail and "read only" not in detail.lower():
            raise
        say(f"  {hostname} đang gắn Custom Domain, đang gỡ để trỏ tunnel")
        release_hostname(args, zone, hostname)
        cf_cli(args, "dns", "records", "delete", str(row["id"]), "--zone", zone_ref(zone), "--force")


def upsert_cname(args: argparse.Namespace, zone: dict, fqdn: str, target: str, comment: str) -> None:
    name = fqdn.rstrip(".").lower()
    existing = as_list(cf_cli(args, "dns", "records", "list", "--zone", zone_ref(zone), "--name", name))
    payload = {
        "type": "CNAME",
        "name": name,
        "content": target,
        "ttl": 1,
        "proxied": True,
        "comment": comment,
    }
    cnames = [row for row in existing if row.get("type") == "CNAME"]
    others = [row for row in existing if row.get("type") in {"A", "AAAA"}]
    for row in others:
        say(f"  xoá {row['type']} {row['name']} để gắn tunnel")
        delete_dns_record(args, zone, row)
    body = json.dumps(payload)
    if cnames:
        current = cnames[0]
        if (
            current.get("content") == target
            and bool(current.get("proxied"))
            and (current.get("comment") or "") == comment
        ):
            say(f"  giữ CNAME {name} -> {target}")
        else:
            say(f"  cập nhật CNAME {name} -> {target}")
            cf_cli(args, "dns", "records", "update", str(current["id"]), "--zone", zone_ref(zone), "--body", body)
        for extra in cnames[1:]:
            delete_dns_record(args, zone, extra)
        return
    say(f"  tạo CNAME {name} -> {target}")
    cf_cli(args, "dns", "records", "create", "--zone", zone_ref(zone), "--body", body)


def delete_bound_records(args: argparse.Namespace, zone: dict, comment: str) -> None:
    rows = list_pages(args, "dns", "records", "list", "--zone", zone_ref(zone), "--comment", comment)
    for row in rows:
        if (row.get("comment") or "") == comment:
            say(f"  xoá {row['type']} {row['name']} ({row['content']})")
            delete_dns_record(args, zone, row)


def enable_https_settings(args: argparse.Namespace, zone: dict) -> None:
    settings = {
        "always_use_https": "on",
        "automatic_https_rewrites": "on",
        "min_tls_version": "1.2",
    }
    for name, value in settings.items():
        try:
            cf_cli(
                args,
                "zones",
                "settings",
                "edit",
                name,
                "--zone",
                zone_ref(zone),
                "--body",
                json.dumps({"value": value}),
            )
            say(f"  Cloudflare {name}={value}")
        except BindError as exc:
            say(f"  bỏ qua {name}: {exc}")


def tunnel_name(cluster: str) -> str:
    return f"exchange-vn-{cluster}"


def find_tunnel(args: argparse.Namespace, name: str) -> dict | None:
    rows = as_list(
        cf_cli(
            args,
            "tunnels",
            "list",
            "--name",
            name,
            "--is-deleted",
            "false",
        )
    )
    return rows[0] if rows else None


def tunnel_token(args: argparse.Namespace, tunnel_id: str) -> str:
    payload = cf_cli(args, "tunnels", "token", "get", tunnel_id)
    if isinstance(payload, str) and payload:
        return payload
    if isinstance(payload, dict):
        token_value = payload.get("token") or payload.get("result") or ""
        if isinstance(token_value, dict):
            token_value = token_value.get("token") or ""
        if token_value:
            return str(token_value)
    raise BindError("Cloudflare không trả tunnel token.")


def ensure_tunnel(args: argparse.Namespace, cluster: str) -> tuple[str, str]:
    name = tunnel_name(cluster)
    current = find_tunnel(args, name)
    if current:
        tunnel_id = str(current["id"])
        say(f"  dùng tunnel {name} ({tunnel_id})")
    else:
        created = as_dict(
            cf_cli(args, "tunnels", "create", "--name", name, "--config-source", "cloudflare")
        )
        tunnel_id = str(created["id"])
        say(f"  tạo tunnel {name} ({tunnel_id})")
        token_value = created.get("token")
        if token_value:
            return tunnel_id, str(token_value)
    return tunnel_id, tunnel_token(args, tunnel_id)


def configure_tunnel(args: argparse.Namespace, tunnel_id: str, hosts: dict[str, str]) -> None:
    ingress = [{"hostname": host, "service": INGRESS_HTTP} for host in hosts.values()]
    ingress.append({"service": "http_status:404"})
    cf_cli(
        args,
        "tunnels",
        "config",
        "update",
        tunnel_id,
        "--tunnel-config-ingress",
        json.dumps(ingress),
    )
    say("  đã gắn hostname vào tunnel, đích là ingress ClusterIP")


def wait_tunnel(args: argparse.Namespace, tunnel_id: str, timeout: int = 180) -> None:
    deadline = time.time() + timeout
    last = ""
    while time.time() < deadline:
        result = as_dict(cf_cli(args, "tunnels", "get", tunnel_id))
        last = str(result.get("status") or "")
        if last == "healthy":
            say("  tunnel healthy")
            return
        time.sleep(5)
    raise BindError(f"Tunnel chưa healthy (status={last})")


def http_path(path: str, service: str, port: int) -> dict:
    return {
        "path": path,
        "pathType": "Prefix",
        "backend": {"service": {"name": service, "port": {"number": port}}},
    }


def upsert_rule(rules: list[dict], host: str, paths: list[dict]) -> None:
    for rule in rules:
        if rule.get("host") == host:
            rule["http"] = {"paths": paths}
            return
    rules.append({"host": host, "http": {"paths": paths}})


def patch_ingress(kubeconfig: str, hosts: dict[str, str]) -> None:
    ui = kubectl_json(kubeconfig, "-n", "exchange-vn", "get", "ingress", "exchange-vn")
    ws = kubectl_json(kubeconfig, "-n", "exchange-vn", "get", "ingress", "exchange-vn-ws")
    ui_rules = ui["spec"].setdefault("rules", [])
    ws_rules = ws["spec"].setdefault("rules", [])

    upsert_rule(
        ui_rules,
        hosts["ui"],
        [http_path("/api", "edge-api", 8888), http_path("/", "frontend", 3000)],
    )
    upsert_rule(ui_rules, hosts["api"], [http_path("/", "edge-api", 8888)])
    upsert_rule(ui_rules, hosts["ops"], [http_path("/", "frontend-admin", 3001)])
    upsert_rule(ws_rules, hosts["ui"], [http_path("/ws", "edge-ws", 8888)])
    upsert_rule(ws_rules, hosts["api"], [http_path("/ws", "edge-ws", 8888)])
    upsert_rule(ws_rules, hosts["ws"], [http_path("/ws", "edge-ws", 8888)])

    for obj in (ui, ws):
        meta = obj["metadata"]
        for key in ("managedFields", "resourceVersion", "uid", "generation", "creationTimestamp"):
            meta.pop(key, None)
        obj.pop("status", None)
        annotations = meta.setdefault("annotations", {})
        # cloudflared gọi ingress bằng HTTP trong cụm. HTTPS công khai do Cloudflare giữ.
        annotations["nginx.ingress.kubernetes.io/ssl-redirect"] = "false"
        kubectl(kubeconfig, "apply", "-f", "-", input_text=json.dumps(obj))
    say("  đã gắn host vào ingress")


def apply_cloudflared(kubeconfig: str, tunnel_token_value: str, replicas: int) -> None:
    secret = {
        "apiVersion": "v1",
        "kind": "Secret",
        "metadata": {"name": "cloudflared-token", "namespace": "ingress-nginx"},
        "type": "Opaque",
        "stringData": {"token": tunnel_token_value},
    }
    deploy = {
        "apiVersion": "apps/v1",
        "kind": "Deployment",
        "metadata": {
            "name": "cloudflared",
            "namespace": "ingress-nginx",
            "labels": {"app": "cloudflared"},
        },
        "spec": {
            "replicas": replicas,
            "selector": {"matchLabels": {"app": "cloudflared"}},
            "template": {
                "metadata": {"labels": {"app": "cloudflared"}},
                "spec": {
                    "securityContext": {
                        "runAsNonRoot": True,
                        "runAsUser": 65532,
                        "seccompProfile": {"type": "RuntimeDefault"},
                    },
                    "containers": [
                        {
                            "name": "cloudflared",
                            "image": CLOUDFLARED_IMAGE,
                            "imagePullPolicy": "IfNotPresent",
                            "command": [
                                "cloudflared",
                                "tunnel",
                                "--no-autoupdate",
                                "--metrics",
                                "0.0.0.0:2000",
                                "run",
                            ],
                            "env": [
                                {
                                    "name": "TUNNEL_TOKEN",
                                    "valueFrom": {
                                        "secretKeyRef": {
                                            "name": "cloudflared-token",
                                            "key": "token",
                                        }
                                    },
                                }
                            ],
                            "livenessProbe": {
                                "httpGet": {"path": "/ready", "port": 2000},
                                "failureThreshold": 3,
                                "initialDelaySeconds": 10,
                                "periodSeconds": 10,
                            },
                            "readinessProbe": {
                                "httpGet": {"path": "/ready", "port": 2000},
                                "failureThreshold": 3,
                                "initialDelaySeconds": 5,
                                "periodSeconds": 10,
                            },
                            "resources": {
                                "requests": {"cpu": "20m", "memory": "64Mi"},
                                "limits": {"cpu": "200m", "memory": "128Mi"},
                            },
                            "securityContext": {
                                "allowPrivilegeEscalation": False,
                                "readOnlyRootFilesystem": True,
                                "capabilities": {"drop": ["ALL"]},
                            },
                            "volumeMounts": [{"name": "tmp", "mountPath": "/tmp"}],
                        }
                    ],
                    "volumes": [{"name": "tmp", "emptyDir": {}}],
                },
            },
        },
    }
    kubectl(kubeconfig, "apply", "-f", "-", input_text=json.dumps(secret))
    kubectl(kubeconfig, "apply", "-f", "-", input_text=json.dumps(deploy))
    kubectl(
        kubeconfig,
        "-n",
        "ingress-nginx",
        "rollout",
        "status",
        "deploy/cloudflared",
        "--timeout=180s",
    )
    say(f"  cloudflared {replicas} replica trong namespace ingress-nginx")


def remove_cloudflared(kubeconfig: str) -> None:
    subprocess.call(
        [
            "kubectl",
            "--kubeconfig",
            kubeconfig,
            "-n",
            "ingress-nginx",
            "delete",
            "deploy/cloudflared",
            "secret/cloudflared-token",
            "--ignore-not-found",
        ]
    )


def patch_config(kubeconfig: str, ui_host: str) -> None:
    data = {
        "PASSKEY_RP_ID": ui_host,
        "PASSKEY_ORIGIN": f"https://{ui_host}",
        "NEXT_PUBLIC_API_URL": f"https://{ui_host}",
        "NEXT_PUBLIC_WS_URL": f"wss://{ui_host}/ws",
        "NEXT_PUBLIC_OPS_BASE_URL": f"https://ops.{ui_host}",
    }
    kubectl(
        kubeconfig,
        "-n",
        "exchange-vn",
        "patch",
        "cm",
        "exchange-vn",
        "--type",
        "merge",
        "-p",
        json.dumps({"data": data}),
    )
    for deploy in ("edge-api", "frontend", "frontend-admin"):
        kubectl(kubeconfig, "-n", "exchange-vn", "rollout", "restart", f"deploy/{deploy}")
    for deploy in ("edge-api", "frontend", "frontend-admin"):
        kubectl(
            kubeconfig,
            "-n",
            "exchange-vn",
            "rollout",
            "status",
            f"deploy/{deploy}",
            "--timeout=180s",
        )
    say("  passkey và URL công khai đã theo tên miền mới")


def wait_https(host: str, timeout: int = 180) -> None:
    deadline = time.time() + timeout
    last = ""
    while time.time() < deadline:
        proc = subprocess.run(
            ["curl", "-sS", "-m", "8", "-o", "/dev/null", "-w", "%{http_code} %{ssl_verify_result}", f"https://{host}/"],
            text=True,
            capture_output=True,
        )
        last = (proc.stdout or proc.stderr or "").strip()
        if proc.returncode == 0 and last.startswith("200 0"):
            say(f"  https://{host} sẵn sàng")
            return
        if proc.returncode == 0 and last.startswith("403 "):
            say(f"  https://{host} đã vào Cloudflare, đang có challenge")
            return
        time.sleep(5)
    raise BindError(f"https://{host} chưa sẵn sàng ({last})")


def cmd_list(args: argparse.Namespace) -> None:
    zones = list_zones(args)
    if not zones:
        raise BindError("Phiên Cloudflare không thấy zone active nào.")
    for zone in zones:
        say(zone["name"])


def cmd_bind(args: argparse.Namespace) -> None:
    ui_host = args.domain.rstrip(".").lower()
    hosts = hosts_for(ui_host)
    zone = find_zone(args, ui_host)
    comment = f"{COMMENT_PREFIX} {args.cluster}"
    replicas = 1 if args.cluster == "demo" else 2
    say(f"Zone {zone['name']}, cụm {args.cluster}, Cloudflare Tunnel")
    warn_certificate_coverage(zone["name"], hosts)
    for fqdn in hosts.values():
        try:
            release_hostname(args, zone, fqdn)
        except BindError:
            # Hostname is free, or the remaining DNS records can still be replaced.
            pass
    tunnel_id, token_value = ensure_tunnel(args, args.cluster)
    configure_tunnel(args, tunnel_id, hosts)
    target = f"{tunnel_id}.cfargotunnel.com"
    for fqdn in hosts.values():
        upsert_cname(args, zone, fqdn, target, comment)
    enable_https_settings(args, zone)
    patch_ingress(args.kubeconfig, hosts)
    apply_cloudflared(args.kubeconfig, token_value, replicas)
    wait_tunnel(args, tunnel_id)
    patch_config(args.kubeconfig, hosts["ui"])
    wait_https(hosts["ui"])
    wait_https(hosts["ops"])
    Path(args.state_dir).mkdir(parents=True, exist_ok=True)
    Path(args.state_dir, f"cloudflare-tunnel-{args.cluster}.json").write_text(
        json.dumps({"id": tunnel_id, "name": tunnel_name(args.cluster), "host": ui_host}, indent=2)
        + "\n"
    )
    say("Xong.")
    say(f"  https://{hosts['ui']}")
    say(f"  https://{hosts['ops']}")


def cmd_unbind(args: argparse.Namespace) -> None:
    zone = find_zone(args, args.domain)
    comment = f"{COMMENT_PREFIX} {args.cluster}"
    say(f"Gỡ bản ghi {comment} trên zone {zone['name']}")
    delete_bound_records(args, zone, comment)
    if args.kubeconfig:
        remove_cloudflared(args.kubeconfig)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="cmd", required=True)

    common = argparse.ArgumentParser(add_help=False)
    common.add_argument("--cf-bin", default=os.environ.get("CLOUDFLARE_CLI", "cloudflare"))
    common.add_argument("--cf-profile", default=os.environ.get("CLOUDFLARE_AUTH_PROFILE", "exchange-bind"))

    p_list = sub.add_parser("list-zones", parents=[common])
    p_list.set_defaults(func=cmd_list)

    p_bind = sub.add_parser("bind", parents=[common])
    p_bind.add_argument("--cluster", choices=("demo", "prod"), required=True)
    p_bind.add_argument("--domain", required=True)
    p_bind.add_argument("--kubeconfig", required=True)
    p_bind.add_argument("--state-dir", required=True)
    p_bind.set_defaults(func=cmd_bind)

    p_unbind = sub.add_parser("unbind", parents=[common])
    p_unbind.add_argument("--cluster", choices=("demo", "prod"), required=True)
    p_unbind.add_argument("--domain", required=True)
    p_unbind.add_argument("--kubeconfig", default="")
    p_unbind.set_defaults(func=cmd_unbind)

    args = parser.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()
