from __future__ import annotations

from dataclasses import asdict, dataclass
from typing import Any

import torch

from .prediction import Region, TransitionTrace, region_center


@dataclass(frozen=True)
class EdgeRewireReport:
    source_cell: int
    replaced_target: int
    proposed_target: int
    replaced_edge_slot: int
    source_metric: str
    source_metric_value: float
    transition_count: int
    transition_energy: float
    transition_stability: float
    neighbors_before: tuple[int, ...]
    neighbors_after: tuple[int, ...]
    semantic_label_used: bool = False
    task_label_used: bool = False

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
        data["neighbors_before"] = list(self.neighbors_before)
        data["neighbors_after"] = list(self.neighbors_after)
        return data


def propose_edge_rewire(field: Any, trace: TransitionTrace) -> EdgeRewireReport | None:
    best = _strongest_transition(trace)
    if best is None:
        return None

    (source_region, target_region), stats = best
    if not source_region or not target_region:
        return None

    edge_index = _as_long_tensor(getattr(field, "edge_index"))
    edge_weight = _as_float_tensor(getattr(field, "edge_weight"))
    if edge_index.ndim != 2 or edge_weight.shape != edge_index.shape:
        return None

    source_cell = _clamp_cell(round(region_center(source_region)), edge_index.shape[0])
    proposed_target = _clamp_cell(round(region_center(target_region)), edge_index.shape[0])
    weights = edge_weight[source_cell]
    replaced_slot = int(torch.argmin(weights).item())
    replaced_target = int(edge_index[source_cell, replaced_slot].item())

    neighbors_before = tuple(int(value) for value in edge_index[source_cell].tolist())
    neighbors_after_list = list(neighbors_before)
    neighbors_after_list[replaced_slot] = proposed_target

    return EdgeRewireReport(
        source_cell=source_cell,
        replaced_target=replaced_target,
        proposed_target=proposed_target,
        replaced_edge_slot=replaced_slot,
        source_metric="transition_support",
        source_metric_value=float(stats.count) + float(stats.transition_stability),
        transition_count=int(stats.count),
        transition_energy=float(stats.transition_energy),
        transition_stability=float(stats.transition_stability),
        neighbors_before=neighbors_before,
        neighbors_after=tuple(neighbors_after_list),
    )


def _strongest_transition(trace: TransitionTrace):
    if not trace.transitions:
        return None
    candidates = [
        (key, stats)
        for key, stats in trace.transitions.items()
        if key[0] and key[1] and stats.count > 0
    ]
    if not candidates:
        return None
    return max(candidates, key=lambda item: (item[1].count, item[1].transition_stability))


def _clamp_cell(value: int, cells: int) -> int:
    return max(0, min(int(value), int(cells) - 1))


def _as_long_tensor(value: Any) -> torch.Tensor:
    if isinstance(value, torch.Tensor):
        return value.detach().clone().to(dtype=torch.long)
    return torch.as_tensor(value, dtype=torch.long)


def _as_float_tensor(value: Any) -> torch.Tensor:
    if isinstance(value, torch.Tensor):
        return value.detach().clone().to(dtype=torch.float32)
    return torch.as_tensor(value, dtype=torch.float32)
