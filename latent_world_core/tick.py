from __future__ import annotations

from dataclasses import dataclass

import torch

from .config import WorldConfig
from .dynamics import (
    DecayReport,
    InhibitionReport,
    PropagationReport,
    apply_adaptive_decay,
    apply_homeostatic_decay,
    apply_inhibition,
    apply_propagation,
)
from .pcn_mesu_plasticity import MesuPlasticityReport, apply_pcn_mesu_plasticity
from .plasticity import PlasticityReport, apply_plasticity
from .reconsolidation import ReconsolidationReport, apply_reconsolidation
from .trace import FieldTransitionTrace


@dataclass(frozen=True)
class TickMetrics:
    tick: int
    active_cells: int
    mean_energy: float
    total_activation: float
    propagation: PropagationReport | None = None
    inhibition: InhibitionReport | None = None
    decay: DecayReport | None = None
    reconsolidation: ReconsolidationReport | None = None
    plasticity: Any | None = None
    transition: FieldTransitionTrace | None = None


def run_tick(field: object, config: WorldConfig, enable_plasticity: bool = True) -> TickMetrics:
    tick_before = field.t
    active_before = int((field.A > config.noise_floor).sum().item())
    energy_before = float(field.E.sum().item())
    field.t += 1

    decay = apply_homeostatic_decay(field, config)
    propagation = apply_propagation(field, config)
    inhibition = apply_inhibition(field, config)
    reconsolidation = apply_reconsolidation(field, config)

    plasticity = None
    if enable_plasticity:
        plasticity = apply_pcn_mesu_plasticity(field, config, field.P)

    active_after = int((field.A > config.noise_floor).sum().item())
    energy_after = float(field.E.sum().item())
    transition = FieldTransitionTrace(
        tick_before=tick_before,
        tick_after=field.t,
        active_before=active_before,
        active_after=active_after,
        energy_before=energy_before,
        energy_after=energy_after,
        reports={"decay": decay, "propagation": propagation, "inhibition": inhibition, "reconsolidation": reconsolidation, "plasticity": plasticity},
    )
    metrics = TickMetrics(
        tick=field.t,
        active_cells=active_after,
        mean_energy=float(field.E.mean().item()),
        total_activation=float(field.A.sum().item()),
        propagation=propagation,
        inhibition=inhibition,
        decay=decay,
        reconsolidation=reconsolidation,
        plasticity=plasticity,
        transition=transition,
    )
    field.history.append(metrics)
    return metrics
