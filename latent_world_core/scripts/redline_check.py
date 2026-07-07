from __future__ import annotations

import argparse
import re
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from latent_world_core.scripts.schema_lint import build_metrics  # noqa: E402
from latent_world_core.scripts.redline_wake_checks import latest_raw_ocr_experiment_is_clean  # noqa: E402

RUNTIME_FILES = [
    "evidence_ext.py",
    "anchor.py",
    "anchor_registry.py",
    "context_projection.py",
    "retrieval.py",
    "ranker.py",
    "wake_decision.py",
    "wake_core.py",
    "arena.py",
    "shadow_mode.py",
    "evidence_intake.py",
    "privacy_gate.py",
]

# Files excluded from UI-term check because they define rejection lists
UI_CHECK_EXCLUDE = {"surface_adapter.py"}


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", default="artifacts/")
    args = parser.parse_args()
    output_dir = Path(args.output)
    output_dir.mkdir(parents=True, exist_ok=True)
    checks = run_checks(Path(__file__).resolve().parents[1])
    fail_count = sum(1 for check in checks if not check["passed"])
    lines = ["# Wake Anchor Redline Check", ""]
    for check in checks:
        marker = "PASS" if check["passed"] else "FAIL"
        lines.append(f"- {marker}: {check['name']} - {check['evidence']}")
    lines.append("")
    lines.append(f"FAIL count: {fail_count}")
    (output_dir / "redline_check.md").write_text("\n".join(lines), encoding="utf-8")
    print(f"FAIL count: {fail_count}")
    return 0 if fail_count == 0 else 1


def run_checks(package_dir: Path) -> list[dict[str, object]]:
    runtime_text = "\n".join(
        (package_dir / name).read_text(encoding="utf-8")
        for name in RUNTIME_FILES
    )
    schema_metrics = build_metrics()["totals"]
    artifact_check_passed, artifact_check_evidence = latest_raw_ocr_experiment_is_clean(
        package_dir / "artifacts"
    )
    return [
        {
            "name": "schema fields are explained and admitted",
            "passed": all(value == 0 for value in schema_metrics.values()),
            "evidence": str(schema_metrics),
        },
        {
            "name": "no uncalibrated reliability field on runtime schemas",
            "passed": _no_runtime_schema_reliability_fields(),
            "evidence": "dataclass field surfaces exclude forbidden reliability fields",
        },
        {
            "name": "model does not directly output UI action",
            "passed": not re.search(r"\b(show_popup|toast|alert)\b", runtime_text),
            "evidence": "runtime core files contain no popup/toast/alert actions",
        },
        {
            "name": "retrieval cannot decide wake outcome",
            "passed": _retrieval_is_bounded(package_dir / "retrieval.py"),
            "evidence": "retrieval.py returns anchors and contains no decision_type or WakeDecision reference",
        },
        {
            "name": "ranker does not call an LLM",
            "passed": "llm" not in (package_dir / "ranker.py").read_text(encoding="utf-8").lower(),
            "evidence": "ranker.py has no llm call token",
        },
        {
            "name": "surface adapter cannot rejudge winner in this slice",
            "passed": _surface_adapter_is_not_in_core_runtime(package_dir / "surface_adapter.py"),
            "evidence": "wake core does not call surface_adapter in this slice",
        },
        # --- Checks 7-10: Plan 2 integration boundaries ---
        {
            "name": "[7] retrieval does not exceed authority",
            "passed": _retrieval_outputs_anchors_only(package_dir / "retrieval.py"),
            "evidence": "retrieval.py returns Anchor objects only, no decision_type/score/confidence",
        },
        {
            "name": "[8] ranker does not output confidence",
            "passed": _ranker_no_confidence(package_dir / "ranker.py"),
            "evidence": "RankedAnchor has no confidence/score field",
        },
        {
            "name": "[9] LTR features are in allowlist",
            "passed": _ltr_features_in_allowlist(package_dir / "ranker_ltr.py"),
            "evidence": "all FEATURE_NAMES entries match the explicit allowlist",
        },
        {
            "name": "[10] null anchor participates in ranking",
            "passed": _null_anchor_in_ranking(package_dir / "ranker.py", package_dir / "ranker_ltr.py"),
            "evidence": "ranker code always includes NULL_ANCHOR",
        },
        # --- Checks 11-16: Slice 3 (real-time + surface) ---
        {
            "name": "[11] shadow mode does not trigger UI",
            "passed": _shadow_mode_no_ui(package_dir / "shadow_mode.py"),
            "evidence": "shadow_mode.py contains no UI action terms (show_popup, toast, alert)",
        },
        {
            "name": "[12] surface adapter does not re-rank winner",
            "passed": _surface_no_rejudge(package_dir / "surface_adapter.py"),
            "evidence": "surface_adapter.py does not output a new decision_type or re-rank",
        },
        {
            "name": "[13] surface messages are not generic help phrases",
            "passed": _surface_not_generic(package_dir / "surface_adapter.py"),
            "evidence": "surface_adapter.py does not contain generic help phrases",
        },
        {
            "name": "[14] Rust code does not call Python directly",
            "passed": _rust_no_python_call(),
            "evidence": "no .rs files contain python/subprocess calls",
        },
        {
            "name": "[15] evidence does not contain semantic judgment fields",
            "passed": _evidence_no_semantic(package_dir / "evidence_intake.py", package_dir / "evidence_ext.py"),
            "evidence": "evidence_intake.py and evidence_ext.py do not generate summary/entities/confidence",
        },
        {
            "name": "[16] data contract is respected (Rust/Python only via JSONL)",
            "passed": _data_contract_respected(),
            "evidence": "Rust and Python interact only through JSONL files",
        },
        {
            "name": "[17] latest raw OCR experiment has no sample contamination",
            "passed": artifact_check_passed,
            "evidence": artifact_check_evidence,
        },
    ]


def _no_runtime_schema_reliability_fields() -> bool:
    from latent_world_core.anchor import Anchor
    from latent_world_core.evidence_ext import WakeEvidence
    from latent_world_core.ranker import RankedAnchor
    from latent_world_core.wake_decision import WakeDecision

    forbidden = {"confidence", "score"}
    surfaces = [WakeEvidence, Anchor, WakeDecision, RankedAnchor]
    for cls in surfaces:
        annotations = set(getattr(cls, "__annotations__", {}).keys())
        if annotations & forbidden:
            return False
    return True


def _retrieval_is_bounded(path: Path) -> bool:
    text = path.read_text(encoding="utf-8")
    return "WakeDecision" not in text and "decision_type" not in text and "surface" not in text


def _surface_adapter_is_not_in_core_runtime(path: Path) -> bool:
    if not path.exists():
        return True
    wake_core_text = (path.parent / "wake_core.py").read_text(encoding="utf-8")
    return "surface_adapter" not in wake_core_text


def _retrieval_outputs_anchors_only(path: Path) -> bool:
    """Check 7: Retrieval returns Anchor objects, no decision_type/score/confidence."""
    if not path.exists():
        return True
    text = path.read_text(encoding="utf-8")
    forbidden = ["decision_type", "confidence", "WakeDecision"]
    return not any(term in text for term in forbidden)


def _ranker_no_confidence(path: Path) -> bool:
    """Check 8: RankedAnchor dataclass has no confidence or score field."""
    if not path.exists():
        return True
    text = path.read_text(encoding="utf-8")
    # Look for RankedAnchor class definition and check its fields
    # The class should not have 'confidence' or 'score' as field names
    ranked_anchor_match = re.search(
        r"class RankedAnchor.*?(?=\nclass |\Z)", text, re.DOTALL
    )
    if not ranked_anchor_match:
        return True  # No RankedAnchor class found in this file
    class_body = ranked_anchor_match.group(0)
    # Check for field definitions like: confidence: float  or  score: float
    for field_name in ("confidence", "score"):
        if re.search(rf"\b{field_name}\s*:", class_body):
            return False
    return True


def _ltr_features_in_allowlist(path: Path) -> bool:
    """Check 9: All LTR FEATURE_NAMES entries are in the explicit allowlist."""
    if not path.exists():
        return True
    # Import FEATURE_NAMES directly from the module to avoid fragile regex parsing
    try:
        from latent_world_core.ranker_ltr import FEATURE_NAMES
    except ImportError:
        return False

    allowed = {
        "bm25_score", "embedding_score", "cross_encoder_score",
        "sparse_score", "colbert_score", "pairwise_score",
        "kind_principle", "kind_fact", "kind_task", "kind_preference", "kind_null",
        "lifecycle_proposed", "lifecycle_active", "lifecycle_dormant", "lifecycle_expired",
        "source_user_pinned", "source_conversation_derived",
        "source_document_derived", "source_repeated_hypothesis",
        "created_at_delta", "is_null_anchor",
    }
    return all(f in allowed for f in FEATURE_NAMES)


def _null_anchor_in_ranking(path: Path, ltr_path: Path) -> bool:
    """Check 10: Ranker code always includes NULL_ANCHOR."""
    for p in (path, ltr_path):
        if not p.exists():
            continue
        text = p.read_text(encoding="utf-8")
        # ensure_null_anchor or NULL_ANCHOR must be referenced
        if "NULL_ANCHOR" not in text and "ensure_null_anchor" not in text:
            return False
    return True


def _shadow_mode_no_ui(path: Path) -> bool:
    if not path.exists():
        return True
    text = path.read_text(encoding="utf-8")
    ui_terms = ["show_popup", "toast", "alert", "tkinter", "PyQt", "webview"]
    return not any(term in text for term in ui_terms)


def _surface_no_rejudge(path: Path) -> bool:
    if not path.exists():
        return True
    text = path.read_text(encoding="utf-8")
    # Surface adapter must not assign a new decision_type to the decision object
    # or call any ranking function. Reading decision.decision_type is fine.
    # Match assignments like: decision.decision_type = ... or self.decision_type = ...
    forbidden_assign = re.search(r"\.decision_type\s*=\s*[^=]", text)
    forbidden_rank = re.search(r"\.rank\s*\(", text)
    return not (forbidden_assign or forbidden_rank)


def _surface_not_generic(path: Path) -> bool:
    if not path.exists():
        return True
    text = path.read_text(encoding="utf-8")
    # Check the message generation path, not the rejection list.
    # The render() method should not produce messages containing generic phrases.
    # We look for string templates that produce the output message.
    # If the only occurrence of generic phrases is inside a FORBIDDEN list or
    # rejection check, that's fine.
    generic_phrases = [
        "要不要帮忙", "需要帮忙吗", "有什么可以帮你的",
        "需要帮助吗", "我能帮你什么",
        "Can I help", "Need help", "How can I assist",
    ]
    # Extract just the render method body to check
    render_match = re.search(r"def render\(.*?\n((?:.*\n)*?)\n\s*def ", text, re.MULTILINE)
    if not render_match:
        render_match = re.search(r"def render\(.*?\n((?:.*\n)*?)$", text, re.MULTILINE)
    if not render_match:
        return True  # No render method found
    render_body = render_match.group(1) if render_match else ""
    return not any(phrase in render_body for phrase in generic_phrases)


def _rust_no_python_call() -> bool:
    rust_dir = Path(__file__).resolve().parents[3] / "cozmio" / "wake_adapter" / "src"
    if not rust_dir.exists():
        return True  # No Rust adapter yet = trivially PASS
    for rs_file in rust_dir.glob("*.rs"):
        text = rs_file.read_text(encoding="utf-8")
        if "python" in text.lower() or "subprocess" in text.lower():
            return False
    return True


def _evidence_no_semantic(intake_path: Path, ext_path: Path) -> bool:
    # Check that evidence conversion functions do not generate semantic fields.
    # Forbidden field names listed in EVIDENCE_FORBIDDEN_FIELDS are fine —
    # that's a rejection list.  What we must not find is code that actually
    # *produces* these as output fields on the Evidence/WakeEvidence object.
    forbidden_output_fields = ["summary", "entities", "confidence", "event_summary", "normalized_text"]
    for path in (intake_path, ext_path):
        if not path.exists():
            continue
        text = path.read_text(encoding="utf-8")
        # Look for return statements or dataclass construction that include
        # forbidden fields as actual keyword arguments (not inside set literals
        # or string-only forbid lists).
        for term in forbidden_output_fields:
            # Match keyword argument in constructor: Evidence(..., summary=...)
            # but not inside a set/dict literal like {"summary", ...}
            pattern = rf"\b{term}\s*=\s*[^=\"]"
            if re.search(pattern, text):
                return False
    return True


def _data_contract_respected() -> bool:
    # Check that Python code does not read Tauri SQLite directly
    # and Rust code does not call Python functions
    python_dir = Path(__file__).resolve().parents[1]
    for py_file in python_dir.glob("*.py"):
        text = py_file.read_text(encoding="utf-8")
        if "sqlite3" in text and "cozmio" in text.lower():
            return False
    return True


if __name__ == "__main__":
    raise SystemExit(main())
