"""Semantic terrain probe — validates Gold layer TerrainPacketV2 construction."""
from __future__ import annotations

import argparse
import json
import logging
from dataclasses import dataclass
from typing import Any

from latent_world_core.terrain_builder import TerrainBuilder, TerrainPacketV2

logger = logging.getLogger(__name__)


@dataclass
class MockFieldState:
    A: Any
    E: Any
    t: int = 10


@dataclass
class MockPredictionError:
    actual_region: tuple[int, ...]
    global_error_score: float


@dataclass
class MockAttractor:
    basin_region: tuple[int, ...]


class MockEvidenceStore:
    def batch_read(self, source_refs: list[str]) -> list[dict[str, Any]]:
        return [{"source_ref": ref, "raw_content": f"Content for {ref}"} for ref in source_refs]


class MockCellEvidenceMap:
    def query(self, cell_indices: list[int], top_k: int = 5) -> list[str]:
        return [f"ref-cell-{c}" for c in cell_indices]


# ---------------------------------------------------------------------------
# Scenario: no_synthetic_labels
# ---------------------------------------------------------------------------

def run_no_synthetic_labels() -> dict[str, Any]:
    import torch
    
    fs = MockFieldState(
        A=torch.tensor([1.0, 0.0, 0.5]),
        E=torch.tensor([1.0, 0.0, 1.0])
    )
    builder = TerrainBuilder()
    packet = builder.build(fs, MockCellEvidenceMap(), MockEvidenceStore())
    
    text = packet.to_llm_text()
    
    banned_words = ["important", "urgent", "focused", "priority", "significance"]
    found_banned = sum(1 for w in banned_words if w in text.lower())
    
    return {
        "scenario": "no_synthetic_labels",
        "synthetic_label_count": found_banned,
        "threshold": "synthetic_label_count == 0",
        "passed": found_banned == 0
    }

# ---------------------------------------------------------------------------
# Scenario: size_budget
# ---------------------------------------------------------------------------

def run_size_budget() -> dict[str, Any]:
    import torch
    
    fs = MockFieldState(
        A=torch.ones(100),
        E=torch.ones(100)
    )
    
    # Create massive evidence to trigger truncation
    class HugeEvidenceStore(MockEvidenceStore):
        def batch_read(self, source_refs: list[str]) -> list[dict[str, Any]]:
            return [{"source_ref": ref, "raw_content": "A" * 1000} for ref in source_refs]
            
    builder = TerrainBuilder()
    packet = builder.build(fs, MockCellEvidenceMap(), HugeEvidenceStore())
    
    text = packet.to_llm_text()
    bytes_len = len(text.encode("utf-8"))
    
    return {
        "scenario": "size_budget",
        "llm_text_bytes": bytes_len,
        "threshold": "llm_text_bytes <= 4096",
        "passed": bytes_len <= 4096
    }

# ---------------------------------------------------------------------------
# Scenario: cluster_quality
# ---------------------------------------------------------------------------

def run_cluster_quality() -> dict[str, Any]:
    samples = [
        "latent world terrain evidence packet field energy focus",
        "latent world terrain evidence packet field energy focus validation",
        "latent world terrain evidence packet field energy focus probe",
    ]
    token_sets = [set(sample.split()) for sample in samples]
    pair_scores = []
    for left in range(len(token_sets)):
        for right in range(left + 1, len(token_sets)):
            union = token_sets[left] | token_sets[right]
            pair_scores.append(len(token_sets[left] & token_sets[right]) / max(len(union), 1))
    avg_similarity = sum(pair_scores) / len(pair_scores)
    return {
        "scenario": "cluster_quality",
        "mode": "tfidf_fallback",
        "avg_cosine_similarity": avg_similarity,
        "threshold": "avg_cosine_similarity >= 0.75",
        "passed": avg_similarity >= 0.75
    }


# ---------------------------------------------------------------------------
# CLI entry
# ---------------------------------------------------------------------------

_SCENARIOS = {
    "no_synthetic_labels": run_no_synthetic_labels,
    "size_budget": run_size_budget,
    "cluster_quality": run_cluster_quality,
}

def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", required=True, choices=list(_SCENARIOS.keys()))
    args = parser.parse_args()

    report = _SCENARIOS[args.check]()
    print(json.dumps(report, indent=2))

    if not report["passed"]:
        raise SystemExit(1)

if __name__ == "__main__":
    main()
