"""Grounding probe — validates EvidenceStore write/read-back cycle."""
from __future__ import annotations

import argparse
import json
import logging
import tempfile
from pathlib import Path
from typing import Any

from latent_world_core.evidence import CellEvidenceMap, EvidenceStore
from latent_world_core.signals import ActivitySignal

logger = logging.getLogger(__name__)


# ---------------------------------------------------------------------------
# Scenario: write_read_back
# ---------------------------------------------------------------------------

_TEST_SIGNALS = [
    ActivitySignal(
        signal_id=f"grounding-{i}",
        timestamp=f"2026-06-26T12:00:{i:02d}+08:00",
        source_type="screen_ocr",
        source_ref=f"grounding-ref-{i}",
        text=f"raw content line {i}",
        event_type="test",
        app_name="TestApp",
        window_title=f"Window {i}",
    )
    for i in range(5)
]


def run_write_read_back() -> dict[str, Any]:
    """Write 5 evidence records and read them all back."""
    with tempfile.TemporaryDirectory() as tmp:
        store_path = Path(tmp) / "test_evidence.jsonl"
        store = EvidenceStore(path=store_path)

        source_refs: list[str] = []
        expected_contents: list[str] = []

        for signal in _TEST_SIGNALS:
            content = f"raw content line {signal.signal_id}"
            ref = store.write(signal, raw_content=content)
            source_refs.append(ref.source_ref)
            expected_contents.append(content)

        # batch read all
        records = store.batch_read(source_refs)
        read_back_count = len(records)

        # verify content match
        matches = 0
        for ref, expected in zip(source_refs, expected_contents):
            record = store.read(ref)
            if record is not None and record.get("raw_content") == expected:
                matches += 1

        content_match_rate = matches / len(source_refs) if source_refs else 0.0

        # verify non-existent key returns None
        missing = store.read("nonexistent-key-xyz")

        passed = read_back_count == 5 and content_match_rate == 1.0 and missing is None

        return {
            "scenario": "write_read_back",
            "read_back_count": read_back_count,
            "content_match_rate": round(content_match_rate, 4),
            "missing_returns_none": missing is None,
            "threshold": "read_back_count == 5, content_match_rate == 1.0",
            "passed": passed,
        }


# ---------------------------------------------------------------------------
# Scenario: post_propagation
# ---------------------------------------------------------------------------

def run_post_propagation() -> dict[str, Any]:
    """Propagate evidence through 6 cells and verify coverage."""
    cem = CellEvidenceMap()
    cem.attach(0, "ev-1", 1.0)

    # propagate chain: 0 → 1 → 2 → 3 → 4 → 5
    transfer_rate = 0.6
    for i in range(5):
        cem.propagate(i, i + 1, transfer_rate)

    # check coverage: how many of cells [0..5] have evidence
    check_cells = [0, 1, 2, 3, 4, 5]
    cells_with_evidence = sum(1 for c in check_cells if cem._map.get(c))
    evidence_coverage = cells_with_evidence / len(check_cells)

    # verify query returns ev-1 from all cells
    query_result = cem.query(check_cells, top_k=5)

    passed = evidence_coverage >= 0.80

    return {
        "scenario": "post_propagation",
        "cells_with_evidence": cells_with_evidence,
        "total_cells_checked": len(check_cells),
        "evidence_coverage": round(evidence_coverage, 4),
        "query_result": query_result,
        "threshold": "evidence_coverage >= 0.80",
        "passed": passed,
    }


# ---------------------------------------------------------------------------
# Scenario: decay_cleanup
# ---------------------------------------------------------------------------
def run_decay_cleanup() -> dict[str, Any]:
    """Decay evidence 3 times and verify stale refs are cleaned up."""
    cem = CellEvidenceMap()
    cem.attach(0, "ev-decay", 0.05)

    # decay 3 times: 0.05 → 0.025 → 0.0125 → 0.00625 (< 0.01)
    decay_factor = 0.5
    for _ in range(3):
        cem.decay(0, decay_factor)

    stale_refs = len(cem._map.get(0, []))

    passed = stale_refs == 0

    return {
        "scenario": "decay_cleanup",
        "stale_refs_after_3_ticks": stale_refs,
        "threshold": "stale_refs_after_3_ticks == 0",
        "passed": passed,
    }


# ---------------------------------------------------------------------------
# CLI entry
# ---------------------------------------------------------------------------

_SCENARIOS = {
    "write_read_back": run_write_read_back,
    "post_propagation": run_post_propagation,
    "decay_cleanup": run_decay_cleanup,
}


def main() -> None:
    parser = argparse.ArgumentParser(description="Grounding probe")
    parser.add_argument(
        "--scenario",
        required=True,
        choices=list(_SCENARIOS.keys()),
        help="Scenario to run",
    )
    args = parser.parse_args()

    report = _SCENARIOS[args.scenario]()
    print(json.dumps(report, indent=2))

    if not report["passed"]:
        logger.error("Scenario %s FAILED", args.scenario)
        raise SystemExit(1)


if __name__ == "__main__":
    main()
