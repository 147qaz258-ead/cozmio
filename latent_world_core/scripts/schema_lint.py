from __future__ import annotations

import json
import sys
from pathlib import Path

PACKAGE_ROOT = Path(__file__).resolve().parents[1]
REPO_ROOT = Path(__file__).resolve().parents[2]
if str(REPO_ROOT) not in sys.path:
    sys.path.insert(0, str(REPO_ROOT))

from latent_world_core.anchor import ANCHOR_ALLOWED_FIELDS, ANCHOR_FORBIDDEN_FIELDS, ANCHOR_REQUIRED_FIELDS
from latent_world_core.anchor import anchor_dataclass_fields
from latent_world_core.evidence_ext import (
    EVIDENCE_ALLOWED_FIELDS,
    EVIDENCE_FORBIDDEN_FIELDS,
    EVIDENCE_REQUIRED_FIELDS,
    evidence_dataclass_fields,
)
from latent_world_core.wake_decision import (
    WAKE_DECISION_ALLOWED_FIELDS,
    WAKE_DECISION_FORBIDDEN_FIELDS,
    WAKE_DECISION_REQUIRED_FIELDS,
    wake_decision_dataclass_fields,
)


def main() -> int:
    metrics = build_metrics()
    Path("metrics.json").write_text(json.dumps(metrics, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(metrics, ensure_ascii=False, indent=2))
    gate = metrics["totals"]
    return 0 if all(value == 0 for value in gate.values()) else 1


def build_metrics() -> dict[str, object]:
    metrics = {
        "WakeEvidence": lint_schema(
            evidence_dataclass_fields(),
            EVIDENCE_ALLOWED_FIELDS,
            EVIDENCE_FORBIDDEN_FIELDS,
            EVIDENCE_REQUIRED_FIELDS,
        ),
        "Anchor": lint_schema(
            anchor_dataclass_fields(),
            ANCHOR_ALLOWED_FIELDS,
            ANCHOR_FORBIDDEN_FIELDS,
            ANCHOR_REQUIRED_FIELDS,
        ),
        "WakeDecision": lint_schema(
            wake_decision_dataclass_fields(),
            WAKE_DECISION_ALLOWED_FIELDS,
            WAKE_DECISION_FORBIDDEN_FIELDS,
            WAKE_DECISION_REQUIRED_FIELDS,
        ),
        "diagnostics": {"dangling_refs": count_dangling_refs()},
    }
    schema_sections = [metrics["WakeEvidence"], metrics["Anchor"], metrics["WakeDecision"]]
    metrics["totals"] = {
        "unknown_fields": sum(value.get("unknown_fields", 0) for value in schema_sections),
        "forbidden_fields": sum(value.get("forbidden_fields", 0) for value in schema_sections),
        "missing_required_fields": sum(
            value.get("missing_required_fields", 0) for value in schema_sections
        ),
    }
    return metrics


def lint_schema(
    dataclass_fields: set[str],
    allowed_fields: set[str],
    forbidden_fields: set[str],
    required_fields: set[str],
) -> dict[str, object]:
    unknown = sorted(dataclass_fields - allowed_fields)
    forbidden = sorted(dataclass_fields & forbidden_fields)
    missing = sorted(required_fields - dataclass_fields)
    return {
        "unknown_fields": len(unknown),
        "forbidden_fields": len(forbidden),
        "missing_required_fields": len(missing),
        "unknown_field_names": unknown,
        "forbidden_field_names": forbidden,
        "missing_required_field_names": missing,
    }


def count_dangling_refs() -> int:
    data_path = PACKAGE_ROOT / "data" / "wake_arena_samples.jsonl"
    if not data_path.exists():
        return 0
    dangling = 0
    for line in data_path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        sample = json.loads(line)
        known = {f"{sample['sample_id']}:event", f"{sample['sample_id']}_event"}
        for anchor in sample.get("anchors", []):
            for ref in anchor.get("evidence_refs", []):
                if ref not in known:
                    dangling += 1
    return dangling


if __name__ == "__main__":
    raise SystemExit(main())
