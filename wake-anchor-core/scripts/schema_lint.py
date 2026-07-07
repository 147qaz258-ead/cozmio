from __future__ import annotations

import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from wake_core.anchor import ANCHOR_ALLOWED_FIELDS, ANCHOR_FORBIDDEN_FIELDS, ANCHOR_REQUIRED_FIELDS
from wake_core.anchor import anchor_dataclass_fields
from wake_core.evidence import (
    EVIDENCE_ALLOWED_FIELDS,
    EVIDENCE_FORBIDDEN_FIELDS,
    EVIDENCE_REQUIRED_FIELDS,
    evidence_dataclass_fields,
)
from wake_core.wake_decision import (
    WAKE_DECISION_ALLOWED_FIELDS,
    WAKE_DECISION_FORBIDDEN_FIELDS,
    WAKE_DECISION_REQUIRED_FIELDS,
    wake_decision_dataclass_fields,
)


def main() -> int:
    metrics = {
        "Evidence": lint_schema(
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
        "references": {"dangling_refs": count_dangling_refs()},
    }
    metrics["total"] = {
        "unknown_fields": sum(value.get("unknown_fields", 0) for value in metrics.values()),
        "forbidden_fields": sum(value.get("forbidden_fields", 0) for value in metrics.values()),
        "missing_required_fields": sum(
            value.get("missing_required_fields", 0) for value in metrics.values()
        ),
        "dangling_refs": metrics["references"]["dangling_refs"],
    }
    Path("metrics.json").write_text(json.dumps(metrics, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps(metrics, ensure_ascii=False, indent=2))
    return 0 if all(value == 0 for value in metrics["total"].values()) else 1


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
    data_path = ROOT / "data" / "wake_arena_samples.jsonl"
    if not data_path.exists():
        return 0
    dangling = 0
    for line in data_path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        sample = json.loads(line)
        known = {f"{sample['sample_id']}_event"}
        for anchor in sample.get("anchors", []):
            for ref in anchor.get("evidence_refs", []):
                if ref not in known:
                    dangling += 1
    return dangling


if __name__ == "__main__":
    raise SystemExit(main())
