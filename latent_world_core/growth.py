from __future__ import annotations

from dataclasses import asdict, dataclass
from typing import Any, Mapping

import torch


Region = tuple[int, ...]


@dataclass(frozen=True)
class GrowthSnapshot:
    active_cells: int
    active_components: int
    total_activation: float
    total_energy: float
    mean_stability: float
    component_regions: tuple[Region, ...]


@dataclass(frozen=True)
class GrowthEvent:
    event_type: str
    source_metric: str
    source_metric_before: float
    source_metric_after: float
    source_metric_delta: float
    region: Region
    semantic_label_used: bool = False
    task_label_used: bool = False

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
        data["region"] = list(self.region)
        return data


def growth_snapshot(state: Any, *, activation_floor: float = 1e-6) -> GrowthSnapshot:
    activation = _as_tensor(_read_value(state, "A", []))
    energy = _as_tensor(_read_value(state, "E", torch.zeros_like(activation)))
    stability = _as_tensor(_read_value(state, "S", torch.zeros_like(activation)))
    if energy.numel() != activation.numel():
        energy = torch.zeros_like(activation)
    if stability.numel() != activation.numel():
        stability = torch.zeros_like(activation)

    active = activation > activation_floor
    components = _active_components(active)
    return GrowthSnapshot(
        active_cells=int(active.sum().item()),
        active_components=len(components),
        total_activation=float(activation.clamp_min(0.0).sum().item()) if activation.numel() else 0.0,
        total_energy=float(energy.clamp_min(0.0).sum().item()) if energy.numel() else 0.0,
        mean_stability=float(stability.clamp(0.0, 1.0).mean().item()) if stability.numel() else 0.0,
        component_regions=tuple(components),
    )


def compare_growth(before: Any, after: Any, *, activation_floor: float = 1e-6) -> list[GrowthEvent]:
    before_snapshot = growth_snapshot(before, activation_floor=activation_floor)
    after_snapshot = growth_snapshot(after, activation_floor=activation_floor)
    events: list[GrowthEvent] = []

    if before_snapshot.active_cells == 0 and after_snapshot.active_cells > 0:
        events.append(
            _event(
                "region_birth",
                "active_cell_count",
                before_snapshot.active_cells,
                after_snapshot.active_cells,
                _largest_region(after_snapshot),
            )
        )

    if after_snapshot.active_components > max(1, before_snapshot.active_components):
        events.append(
            _event(
                "region_split",
                "active_component_count",
                before_snapshot.active_components,
                after_snapshot.active_components,
                _largest_region(after_snapshot),
            )
        )

    if before_snapshot.active_components > 1 and after_snapshot.active_components < before_snapshot.active_components:
        events.append(
            _event(
                "region_merge",
                "active_component_count",
                before_snapshot.active_components,
                after_snapshot.active_components,
                _largest_region(after_snapshot),
            )
        )

    energy_drop = before_snapshot.total_energy - after_snapshot.total_energy
    if before_snapshot.active_cells > 0 and after_snapshot.active_cells < before_snapshot.active_cells and energy_drop > 0.0:
        events.append(
            _event(
                "region_retire",
                "total_energy",
                before_snapshot.total_energy,
                after_snapshot.total_energy,
                _largest_region(before_snapshot),
            )
        )

    return events


def snapshots_to_dict(before: Any, after: Any) -> dict[str, Any]:
    before_snapshot = growth_snapshot(before)
    after_snapshot = growth_snapshot(after)
    return {
        "before": _snapshot_to_dict(before_snapshot),
        "after": _snapshot_to_dict(after_snapshot),
        "delta": {
            "active_cells": after_snapshot.active_cells - before_snapshot.active_cells,
            "active_components": after_snapshot.active_components - before_snapshot.active_components,
            "total_activation": after_snapshot.total_activation - before_snapshot.total_activation,
            "total_energy": after_snapshot.total_energy - before_snapshot.total_energy,
            "mean_stability": after_snapshot.mean_stability - before_snapshot.mean_stability,
        },
    }


def _event(event_type: str, source_metric: str, before: float, after: float, region: Region) -> GrowthEvent:
    return GrowthEvent(
        event_type=event_type,
        source_metric=source_metric,
        source_metric_before=float(before),
        source_metric_after=float(after),
        source_metric_delta=float(after) - float(before),
        region=region,
    )


def _active_components(active: torch.Tensor) -> list[Region]:
    indices = torch.nonzero(active, as_tuple=False).flatten().tolist()
    if not indices:
        return []

    regions: list[list[int]] = [[int(indices[0])]]
    for idx in indices[1:]:
        idx = int(idx)
        if idx == regions[-1][-1] + 1:
            regions[-1].append(idx)
        else:
            regions.append([idx])

    if len(regions) > 1 and regions[0][0] == 0 and regions[-1][-1] == int(active.numel()) - 1:
        regions[0] = regions[-1] + regions[0]
        regions.pop()

    return [tuple(region) for region in regions]


def _largest_region(snapshot: GrowthSnapshot) -> Region:
    if not snapshot.component_regions:
        return ()
    return max(snapshot.component_regions, key=len)


def _snapshot_to_dict(snapshot: GrowthSnapshot) -> dict[str, Any]:
    data = asdict(snapshot)
    data["component_regions"] = [list(region) for region in snapshot.component_regions]
    return data


def _read_value(state: Any, name: str, default: Any = None) -> Any:
    if isinstance(state, Mapping):
        return state.get(name, default)
    return getattr(state, name, default)


def _as_tensor(value: Any) -> torch.Tensor:
    if isinstance(value, torch.Tensor):
        return value.detach().clone().to(dtype=torch.float32)
    return torch.as_tensor(value, dtype=torch.float32)
