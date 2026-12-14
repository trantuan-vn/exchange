#!/usr/bin/env python3
"""Reject a lab Deployment that both holds the in-memory book and serves the API
when its replica count is not 1. The prod overlay is not the lab tree.
Lab also must not carry the scale loop (no HPA, no Prometheus rules).
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
LAB = ROOT / "deploy" / "k8s" / "vn"
PROD = LAB / "overlays" / "prod"

SCALE_KINDS = {"HorizontalPodAutoscaler", "PrometheusRule", "ServiceMonitor", "PodMonitor"}


def documents(text: str) -> list[str]:
    parts = re.split(r"(?m)^---\s*$", text)
    return [part for part in parts if part.strip()]


def kind_of(doc: str) -> str:
    match = re.search(r"(?m)^kind:\s*(\S+)\s*$", doc)
    return match.group(1) if match else ""


def name_of(doc: str) -> str:
    match = re.search(r"(?m)^  name:\s*(\S+)\s*$", doc)
    return match.group(1) if match else ""


def book_and_api(doc: str) -> bool:
    if kind_of(doc) != "Deployment":
        return False
    if not re.search(r"(?m)^[ \t]*image:\s*exchange-backend(?::|\s|$)", doc):
        return False
    if re.search(r"(?m)^[ \t]*command:", doc):
        return False
    return True


def replicas_of(doc: str) -> int | None:
    match = re.search(r"(?m)^  replicas:\s*(\d+)\s*$", doc)
    if not match:
        return 1
    return int(match.group(1))


def lab_files() -> list[Path]:
    files = []
    for path in sorted(LAB.rglob("*.yaml")):
        if "overlays" in path.parts:
            continue
        files.append(path)
    return files


def check_lab() -> list[str]:
    errors = []
    for path in lab_files():
        text = path.read_text(encoding="utf-8")
        for doc in documents(text):
            kind = kind_of(doc)
            if kind in SCALE_KINDS or kind in {"NetworkPolicy", "PriorityClass"}:
                errors.append(f"{path.relative_to(ROOT)}: lab must not include {kind}")
            if book_and_api(doc) and replicas_of(doc) != 1:
                errors.append(
                    f"{path.relative_to(ROOT)}: Deployment {name_of(doc)} holds the book and serves the API with replicas {replicas_of(doc)}"
                )
    return errors


def policy_value(text: str, key: str) -> str | None:
    match = re.search(rf"(?m)^  {re.escape(key)}:\s*\"?(\d+)\"?\s*$", text)
    return match.group(1) if match else None


def hpa_targets(text: str) -> list[tuple[str, str]]:
    found = []
    for doc in documents(text):
        if kind_of(doc) != "HorizontalPodAutoscaler":
            continue
        name = re.search(r"(?m)^    name:\s*(\S+)\s*$", doc)
        replicas = re.search(r"(?m)^  maxReplicas:\s*(\d+)\s*$", doc)
        if name and replicas:
            found.append((name.group(1), replicas.group(1)))
    return found


def prod_docs() -> list[str]:
    docs = []
    for path in sorted(PROD.glob("*.yaml")):
        docs.extend(documents(path.read_text(encoding="utf-8")))
    return docs


def check_prod() -> list[str]:
    errors = []
    hpa = (PROD / "hpa.yaml").read_text(encoding="utf-8")
    policy = (PROD / "scale-policy.yaml").read_text(encoding="utf-8")
    targets = hpa_targets(hpa)
    names = [name for name, _ in targets]
    allowed = {"frontend", "frontend-admin", "edge-api", "edge-ws"}
    if set(names) != allowed:
        errors.append(f"prod HPA targets {names}, want {sorted(allowed)}")
    expected = {
        "frontend": policy_value(policy, "frontend_max_replicas"),
        "frontend-admin": policy_value(policy, "frontend_admin_max_replicas"),
        "edge-api": policy_value(policy, "edge_api_max_replicas"),
        "edge-ws": policy_value(policy, "edge_ws_max_replicas"),
    }
    for name, replicas in targets:
        if expected.get(name) != replicas:
            errors.append(
                f"prod HPA {name} maxReplicas {replicas} does not match scale-policy {expected.get(name)}"
            )
    for doc in prod_docs():
        if kind_of(doc) != "HorizontalPodAutoscaler":
            continue
        if re.search(r"(?m)^    name: (backend|sequencer)\s*$", doc):
            errors.append("prod HPA must not target backend or sequencer")
    patch = (PROD / "backend-patch.yaml").read_text(encoding="utf-8")
    if not re.search(r"(?m)^  path: /spec/replicas\n  value: 0\s*$", patch):
        errors.append("prod combined backend must stay at replicas 0")
    sequencer = next(
        (
            doc
            for doc in prod_docs()
            if kind_of(doc) == "Deployment" and name_of(doc) == "sequencer"
        ),
        "",
    )
    if not sequencer:
        errors.append("prod sequencer Deployment is missing")
    elif replicas_of(sequencer) != 2 or "maxUnavailable: 0" not in sequencer or "maxSurge: 1" not in sequencer:
        errors.append("prod sequencer must be replicas 2 with maxUnavailable 0 and maxSurge 1")
    elif not re.search(r"sequencer", sequencer):
        errors.append("prod sequencer container must set a command")
    return errors


def cpu_millis(value: str) -> int:
    value = value.strip().strip("\"'")
    if value.endswith("m"):
        return int(value[:-1])
    return int(float(value) * 1000)


def mem_mi(value: str) -> int:
    value = value.strip().strip("\"'")
    if value.endswith("Gi"):
        return int(value[:-2]) * 1024
    if value.endswith("Mi"):
        return int(value[:-2])
    raise ValueError(value)


def resource_pairs(doc: str, heading: str) -> list[tuple[int, int]]:
    found = []
    for block in re.findall(rf"(?m)^ {{12}}{heading}:\n((?: {{14}}\S.*\n)+)", doc):
        cpu = re.search(r'(?m)^ {14}cpu:\s*("?[0-9.]+m?"?)\s*$', block)
        mem = re.search(r"(?m)^ {14}memory:\s*(\S+)\s*$", block)
        if cpu and mem:
            found.append((cpu_millis(cpu.group(1)), mem_mi(mem.group(1))))
    return found


def pool_of(doc: str) -> str | None:
    match = re.search(r"(?m)^ {8}pool:\s*(\S+)\s*$", doc)
    return match.group(1) if match else None


def has_replicas(doc: str) -> bool:
    return re.search(r"(?m)^  replicas:\s*\d+\s*$", doc) is not None


def hpa_mins(text: str) -> dict[str, int]:
    found = {}
    for doc in documents(text):
        if kind_of(doc) != "HorizontalPodAutoscaler":
            continue
        name = name_of(doc)
        replicas = re.search(r"(?m)^  minReplicas:\s*(\d+)\s*$", doc)
        if name and replicas:
            found[name] = int(replicas.group(1))
    return found


def workloads() -> dict[str, dict]:
    found: dict[str, dict] = {}
    paths = lab_files() + sorted(PROD.glob("*.yaml"))
    for path in paths:
        for doc in documents(path.read_text(encoding="utf-8")):
            if kind_of(doc) not in {"Deployment", "StatefulSet"}:
                continue
            name = name_of(doc)
            if not name:
                continue
            current = found.setdefault(
                name,
                {"replicas": 1, "cpu": None, "mem": None, "pool": None},
            )
            if has_replicas(doc):
                current["replicas"] = replicas_of(doc)
            pairs = resource_pairs(doc, "requests")
            if pairs:
                current["cpu"] = sum(cpu for cpu, _ in pairs)
                current["mem"] = sum(mem for _, mem in pairs)
            pool = pool_of(doc)
            if pool:
                current["pool"] = pool
    mins = hpa_mins((PROD / "hpa.yaml").read_text(encoding="utf-8"))
    for name, minimum in mins.items():
        if name in found:
            found[name]["replicas"] = minimum
    return found


def doc_named(kind: str, name: str) -> str:
    for doc in prod_docs():
        if kind_of(doc) == kind and name_of(doc) == name:
            return doc
    return ""


def check_s5() -> list[str]:
    errors = []
    policy = (PROD / "scale-policy.yaml").read_text(encoding="utf-8")
    node_cpu = policy_value(policy, "edge_node_cpu_millis")
    node_mem = policy_value(policy, "edge_node_memory_mi")
    if node_cpu is None or node_mem is None:
        return ["scale-policy is missing the edge node size"]
    node_cpu_i = int(node_cpu)
    node_mem_i = int(node_mem)
    rows = workloads()
    cpu_sum = 0
    mem_sum = 0
    for name, row in sorted(rows.items()):
        if row["pool"] != "edge" or name == "edge-overprovisioning":
            continue
        if row["cpu"] is None or row["mem"] is None:
            errors.append(f"{name} is on the edge pool without requests")
            continue
        cpu_sum += row["replicas"] * row["cpu"]
        mem_sum += row["replicas"] * row["mem"]
    if cpu_sum == 0 or mem_sum == 0:
        errors.append("edge pool has no workload requests to reserve")
    else:
        nodes = max(
            (cpu_sum + node_cpu_i - 1) // node_cpu_i,
            (mem_sum + node_mem_i - 1) // node_mem_i,
        )
        spare = doc_named("Deployment", "edge-overprovisioning")
        if not spare:
            errors.append("edge spare Deployment is missing")
        else:
            if replicas_of(spare) != nodes:
                errors.append(
                    f"edge spare replicas {replicas_of(spare)} != {nodes} nodes "
                    f"for {cpu_sum}m and {mem_sum}Mi"
                )
            pairs = resource_pairs(spare, "requests")
            limits = resource_pairs(spare, "limits")
            if pairs != [(node_cpu_i, node_mem_i)] or limits != pairs:
                errors.append(
                    f"edge spare requests {pairs} limits {limits}, want one node "
                    f"{node_cpu_i}m/{node_mem_i}Mi"
                )
            if "priorityClassName: edge-overprovisioning" not in spare:
                errors.append("edge spare is not the low priority class")
            if pool_of(spare) != "edge":
                errors.append("edge spare is not on the edge pool")
    required_pools = {
        "frontend": "edge",
        "frontend-admin": "edge",
        "edge-api": "edge",
        "edge-ws": "edge",
        "ops": "edge",
        "bots": "edge",
        "sequencer": "trade",
        "nats": "data",
        "redis": "data",
        "ingest": "data",
        "surveillance": "data",
        "clickhouse": "data",
        "vault": "data",
        "object-storage": "data",
        "vault-token-renewer": "data",
        "signer": "custody",
        "mpc-coordinator": "custody",
        "mpc-1": "custody",
        "mpc-2": "custody",
        "mpc-3": "custody",
        "custodyd": "custody",
        "fiatd": "custody",
    }
    for name, pool in required_pools.items():
        row = rows.get(name)
        if row is None:
            errors.append(f"{name} is missing from the prod workloads")
        elif row["pool"] != pool:
            errors.append(f"{name} pool is {row['pool']}, want {pool}")
    sequencer = doc_named("Deployment", "sequencer")
    if "requiredDuringSchedulingIgnoredDuringExecution" not in sequencer:
        errors.append("sequencer anti-affinity is not required")
    if "kubernetes.io/hostname" not in sequencer:
        errors.append("sequencer anti-affinity is not per node")
    if "value: trade" not in sequencer:
        errors.append("sequencer is missing the trade toleration")
    req = resource_pairs(sequencer, "requests")
    lim = resource_pairs(sequencer, "limits")
    if not req or req != lim:
        errors.append(f"sequencer QoS is not Guaranteed: requests {req} limits {lim}")
    nats = doc_named("StatefulSet", "nats")
    if replicas_of(nats) != 3:
        errors.append("NATS must be 3 pods on the data pool")
    if "requiredDuringSchedulingIgnoredDuringExecution" not in nats:
        errors.append("NATS pods must not share a node")
    bots_env = (PROD / "pool-bots-env.yaml").read_text(encoding="utf-8")
    if "http://edge-api:8888" not in bots_env:
        errors.append("bots must call the edge-api order door")
    if "sequencer" in bots_env or "9101" in bots_env:
        errors.append("bots must not target the sequencer")
    names = {name_of(doc) for doc in prod_docs() if kind_of(doc) == "NetworkPolicy"}
    needed = {
        "default-deny-ingress",
        "sequencer-commands",
        "edge-ws",
        "bots-edge-api",
        "custody-signer",
        "custody-coordinator",
        "custody-participant",
        "postgres-primary",
        "postgres-replica",
    }
    missing = needed - names
    if missing:
        errors.append(f"prod NetworkPolicy missing {sorted(missing)}")
    edge_ws = doc_named("NetworkPolicy", "edge-ws")
    if "instanceRole: replica" not in edge_ws or "instanceRole: primary" in edge_ws:
        errors.append("edge-ws must egress to the replica and not the primary")
    bots_pol = doc_named("NetworkPolicy", "bots-edge-api")
    if "9101" in bots_pol or "app: edge-api" not in bots_pol:
        errors.append("bots network policy must allow only the edge-api door")
    commands = doc_named("NetworkPolicy", "sequencer-commands")
    if "app: edge-api" not in commands or "9101" not in commands:
        errors.append("sequencer command port must accept edge-api")
    if "exchange.vn/ingress" in commands:
        errors.append("sequencer must not accept the public ingress")
    postgres = (PROD / "postgres-cnpg.yaml").read_text(encoding="utf-8")
    if postgres.count("pool: data") < 2:
        errors.append("postgres and pgbouncer must select the data pool")
    pools = (PROD / "pools.yaml").read_text(encoding="utf-8")
    for key in ("edge:", "trade:", "data:", "custody:", "autoscaler: edge"):
        if key not in pools:
            errors.append(f"node-pools ConfigMap is missing {key}")
    return errors


def self_test() -> list[str]:
    errors = []
    bad = """
apiVersion: apps/v1
kind: Deployment
metadata:
  name: backend
spec:
  replicas: 2
  template:
    spec:
      containers:
        - name: backend
          image: exchange-backend:vn
"""
    if not book_and_api(bad) or replicas_of(bad) == 1:
        errors.append("self-test did not reject replicas 2")
    good = bad.replace("replicas: 2", "replicas: 1")
    if not book_and_api(good) or replicas_of(good) != 1:
        errors.append("self-test rejected replicas 1")
    edged = bad.replace("replicas: 2", "replicas: 2") + "\n          command: [edge-api]\n"
    if book_and_api(edged):
        errors.append("self-test treated a commanded container as the combined process")
    return errors


def main() -> int:
    errors = check_lab() + check_prod() + check_s5() + self_test()
    if errors:
        for error in errors:
            print(error, file=sys.stderr)
        return 1
    print("lab book+api deployment is replicas 1; prod sequencer is fenced; S5 pools and edge spare match")
    return 0


if __name__ == "__main__":
    sys.exit(main())
