from __future__ import annotations

import json
from pathlib import Path
from typing import Any

from .baselines import MeanDeltaCandidate, PersistenceCandidate
from .current_field_candidate import CurrentFieldCandidate
from .gui_action_trace_candidate import GUIActionTraceCandidate
from .learned_gru_candidate import LearnedGRUCandidate
from .offline_sequence_gru_candidate import OfflineSequenceGRUCandidate
from .pretrained_embedding_sequence import PretrainedEmbeddingSequenceCandidate
from .torchrl_rssm_candidate import TorchRLRSSMCandidate


INTERNAL_CANDIDATES = {
    "persistence": PersistenceCandidate,
    "mean_delta": MeanDeltaCandidate,
    "current_field_candidate": CurrentFieldCandidate,
    "learned_gru_candidate": LearnedGRUCandidate,
    "offline_sequence_gru": OfflineSequenceGRUCandidate,
}
EXTERNAL_CANDIDATES = {
    "pretrained_embedding_sequence": PretrainedEmbeddingSequenceCandidate,
    "torchrl_rssm": TorchRLRSSMCandidate,
    "gui_action_trace": GUIActionTraceCandidate,
}


def read_probe_report(path: Path | None) -> dict[str, Any]:
    if path is None or not path.exists():
        return {}
    with path.open("r", encoding="utf-8") as handle:
        value = json.load(handle)
    return value if isinstance(value, dict) else {}


def integrated_external_ids(probe_report: dict[str, Any]) -> set[str]:
    results = probe_report.get("results") if isinstance(probe_report.get("results"), dict) else {}
    return {candidate_id for candidate_id, row in results.items() if isinstance(row, dict) and row.get("integrated") is True}


def build_candidate(candidate_id: str, *, artifact_dir: Path, probe_report: dict[str, Any] | None = None) -> Any:
    probe_report = probe_report or {}
    if candidate_id in INTERNAL_CANDIDATES:
        return INTERNAL_CANDIDATES[candidate_id]({"artifact_dir": str(artifact_dir)})
    if candidate_id == "gui_action_trace":
        return GUIActionTraceCandidate({"artifact_dir": str(artifact_dir), "rp0_integrated": candidate_id in integrated_external_ids(probe_report)})
    if candidate_id == "torchrl_rssm":
        return TorchRLRSSMCandidate({"artifact_dir": str(artifact_dir), "rp0_integrated": candidate_id in integrated_external_ids(probe_report)})
    if candidate_id in EXTERNAL_CANDIDATES:
        return EXTERNAL_CANDIDATES[candidate_id]({"artifact_dir": str(artifact_dir)})
    raise KeyError(f"unknown Round 2 candidate: {candidate_id}")


def candidate_ids(include_external: bool = True) -> list[str]:
    ids = list(INTERNAL_CANDIDATES)
    if include_external:
        ids.extend(EXTERNAL_CANDIDATES)
    return ids
