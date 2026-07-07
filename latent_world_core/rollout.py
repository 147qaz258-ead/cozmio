from __future__ import annotations

from dataclasses import asdict, dataclass
from typing import Any

import torch

from .encoding import DisturbanceVector
from .prediction import RolloutCandidate, action_conditioned_rollout


@dataclass(frozen=True)
class ModelHypothesis:
    hypothesis_vector: list[float]
    interpretation_vector: list[float]
    possible_need_vector: list[float]
    intervention_mode_vector: list[float]
    expected_delta: list[float]
    confidence: float
    evidence_refs: list[dict[str, Any]]
    llm_direct_task_label_as_truth: bool = False

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def create_rollout_candidates(state: Any) -> list[RolloutCandidate]:
    activation = _read_tensor(state, "A")
    size = int(activation.numel())
    return action_conditioned_rollout(
        state,
        {
            "observe": torch.zeros(size),
            "preserve": torch.full((size,), -0.02),
            "resume": torch.linspace(-0.03, 0.04, size) if size else torch.zeros(0),
            "defer": torch.full((size,), 0.03),
        },
        base_prediction_error=float(_read_tensor(state, "P").mean().item()) if size else 0.0,
    )


def hypothesis_from_packet(packet: dict[str, Any], candidates: list[RolloutCandidate]) -> ModelHypothesis:
    best = candidates[0]
    delta = best.expected_delta.detach().clone().flatten()[:128]
    if delta.numel() < 128:
        delta = torch.nn.functional.pad(delta, (0, 128 - int(delta.numel())))
    if float(torch.linalg.vector_norm(delta).item()) <= 0.0:
        delta[0] = 1.0
    z = (delta / torch.linalg.vector_norm(delta)).tolist()
    refs = packet.get("evidence_refs", [])
    return ModelHypothesis(
        hypothesis_vector=z,
        interpretation_vector=z,
        possible_need_vector=z,
        intervention_mode_vector=z,
        expected_delta=best.expected_delta.detach().flatten()[:16].tolist(),
        confidence=best.confidence,
        evidence_refs=refs if isinstance(refs, list) else [],
        llm_direct_task_label_as_truth=False,
    )


def hypothesis_to_disturbance(hypothesis: ModelHypothesis) -> DisturbanceVector:
    return DisturbanceVector(
        z=torch.as_tensor(hypothesis.hypothesis_vector, dtype=torch.float32),
        strength=max(0.1, min(1.0, hypothesis.confidence)),
        source_ref="rollout:hypothesis",
        encoder_name="mock_thinker_vector_provider",
        raw_dim=128,
        projected_dim=128,
        source={"source_type": "terrain_rollout", "source_ref": "rollout:hypothesis"},
        provenance={"terrain_digest_used": True, "raw_evidence_used_as_truth": False},
        modality_mix={"hypothesis": 1.0},
        confidence=hypothesis.confidence,
        random_generated=False,
        hash_only=False,
    )


def _read_tensor(state: Any, name: str) -> torch.Tensor:
    value = state.get(name, []) if isinstance(state, dict) else getattr(state, name, [])
    if isinstance(value, torch.Tensor):
        return value.detach().clone().to(dtype=torch.float32)
    return torch.as_tensor(value, dtype=torch.float32)

