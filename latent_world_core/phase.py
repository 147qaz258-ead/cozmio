from __future__ import annotations

from dataclasses import asdict, dataclass
from typing import Any, Mapping

import torch

from .growth import growth_snapshot


@dataclass(frozen=True)
class PhaseSnapshot:
    phase: str
    active_density: float
    active_components: int
    mean_energy: float
    mean_stability: float
    prediction_error_energy: float


@dataclass(frozen=True)
class PhaseTransitionReport:
    stage: int
    phase_before: str
    phase_after: str
    transition_supported: bool
    source_metric: str
    source_metric_before: float
    source_metric_after: float
    source_metric_delta: float
    semantic_label_used: bool = False
    task_label_used: bool = False

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def phase_snapshot(state: Any) -> PhaseSnapshot:
    activation = _as_tensor(_read_value(state, "A", []))
    energy = _as_tensor(_read_value(state, "E", torch.zeros_like(activation)))
    prediction_error = _as_tensor(_read_value(state, "P", torch.zeros_like(activation)))
    if energy.numel() != activation.numel():
        energy = torch.zeros_like(activation)
    if prediction_error.numel() != activation.numel():
        prediction_error = torch.zeros_like(activation)

    growth = growth_snapshot(state)
    cell_count = max(1, int(activation.numel()))
    active_density = float(growth.active_cells) / float(cell_count)
    mean_energy = float(energy.clamp_min(0.0).mean().item()) if energy.numel() else 0.0
    prediction_error_energy = (
        float((prediction_error.clamp_min(0.0) * (1.0 + energy.clamp_min(0.0))).mean().item())
        if energy.numel()
        else 0.0
    )
    phase = _classify_phase(
        active_density=active_density,
        active_components=growth.active_components,
        mean_stability=growth.mean_stability,
        prediction_error_energy=prediction_error_energy,
    )
    return PhaseSnapshot(
        phase=phase,
        active_density=active_density,
        active_components=growth.active_components,
        mean_energy=mean_energy,
        mean_stability=growth.mean_stability,
        prediction_error_energy=prediction_error_energy,
    )


def phase_transition(before: Any, after: Any) -> PhaseTransitionReport:
    before_snapshot = phase_snapshot(before)
    after_snapshot = phase_snapshot(after)
    source_metric = _dominant_metric(before_snapshot, after_snapshot)
    before_value = float(getattr(before_snapshot, source_metric))
    after_value = float(getattr(after_snapshot, source_metric))
    return PhaseTransitionReport(
        stage=2,
        phase_before=before_snapshot.phase,
        phase_after=after_snapshot.phase,
        transition_supported=before_snapshot.phase != after_snapshot.phase,
        source_metric=source_metric,
        source_metric_before=before_value,
        source_metric_after=after_value,
        source_metric_delta=after_value - before_value,
    )


def phase_snapshots_to_dict(before: Any, after: Any) -> dict[str, Any]:
    return {
        "before": asdict(phase_snapshot(before)),
        "after": asdict(phase_snapshot(after)),
    }


def _classify_phase(
    *,
    active_density: float,
    active_components: int,
    mean_stability: float,
    prediction_error_energy: float,
) -> str:
    if active_density <= 0.0:
        return "dormant"
    if active_components >= 2 and prediction_error_energy > 0.02:
        return "expanding"
    if mean_stability >= 0.65 and prediction_error_energy <= 0.02:
        return "stabilizing"
    return "active"


def _dominant_metric(before: PhaseSnapshot, after: PhaseSnapshot) -> str:
    candidates = {
        "active_density": abs(after.active_density - before.active_density),
        "mean_stability": abs(after.mean_stability - before.mean_stability),
        "prediction_error_energy": abs(after.prediction_error_energy - before.prediction_error_energy),
    }
    return max(candidates.items(), key=lambda item: item[1])[0]


def _read_value(state: Any, name: str, default: Any = None) -> Any:
    if isinstance(state, Mapping):
        return state.get(name, default)
    return getattr(state, name, default)


def _as_tensor(value: Any) -> torch.Tensor:
    if isinstance(value, torch.Tensor):
        return value.detach().clone().to(dtype=torch.float32)
    return torch.as_tensor(value, dtype=torch.float32)
