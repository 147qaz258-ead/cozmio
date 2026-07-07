from __future__ import annotations

from dataclasses import dataclass
from typing import Any

import torch

from .prediction import AttractorCandidate, LowEnergyPath, TransitionTrace, _as_tensor, _read_value


@dataclass
class ActionPressureReadout:
    instability: float
    novelty: float
    prediction_error_energy: float
    attractor_strength: float
    path_depth: float
    energy_gradient: float


class ActionPressure:
    def read(
        self,
        state: Any,
        *,
        trace: TransitionTrace | None = None,
        attractor: AttractorCandidate | None = None,
        path: tuple[tuple[int, ...], ...] | None = None,
    ) -> ActionPressureReadout:
        energy = _as_tensor(_read_value(state, "E", []))
        prediction_error = _as_tensor(_read_value(state, "P", torch.zeros_like(energy)))
        stability = _as_tensor(_read_value(state, "S", torch.zeros_like(energy)))
        activation = _as_tensor(_read_value(state, "A", torch.zeros_like(energy)))

        instability = float((1.0 - stability.clamp(0.0, 1.0)).mean().item()) if stability.numel() else 0.0
        novelty = _novelty(activation, stability)
        prediction_error_energy = float((prediction_error * (1.0 + energy)).mean().item()) if energy.numel() else 0.0
        attractor_strength = float(attractor.basin_stability) if attractor is not None else 0.0
        path_depth = LowEnergyPath().path_depth(trace, path) if trace is not None and path is not None else 0.0
        energy_gradient = _energy_gradient(energy)
        return ActionPressureReadout(
            instability=instability,
            novelty=novelty,
            prediction_error_energy=prediction_error_energy,
            attractor_strength=attractor_strength,
            path_depth=path_depth,
            energy_gradient=energy_gradient,
        )


def _novelty(activation: torch.Tensor, stability: torch.Tensor) -> float:
    if activation.numel() == 0:
        return 0.0
    if stability.numel() != activation.numel():
        stability = torch.zeros_like(activation)
    active = activation.clamp_min(0.0)
    unstable_active = active * (1.0 - stability.clamp(0.0, 1.0))
    return float(unstable_active.mean().item())


def _energy_gradient(energy: torch.Tensor) -> float:
    if energy.numel() < 2:
        return 0.0
    sorted_energy = torch.sort(energy).values
    return float((sorted_energy[-1] - sorted_energy[0]).item())


ActivityPressureReadout = ActionPressureReadout
ActivityPressure = ActionPressure
