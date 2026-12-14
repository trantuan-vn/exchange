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
            if kind in SCALE_KINDS:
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
    errors = check_lab() + check_prod() + self_test()
    if errors:
        for error in errors:
            print(error, file=sys.stderr)
        return 1
    print("lab book+api deployment is replicas 1; prod sequencer is fenced and edge HPA is on")
    return 0


if __name__ == "__main__":
    sys.exit(main())
