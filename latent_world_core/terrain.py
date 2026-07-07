from __future__ import annotations

import json
from dataclasses import asdict, dataclass
from pathlib import Path
from typing import Any

import torch

from .evidence import EvidenceRef
from .prediction import AttractorCandidate, LowEnergyPathReport, PredictionErrorReport, active_region_from_state
from .pressure import ActivityPressureReadout
from .terrain_builder import TerrainBuilder


@dataclass(frozen=True)
class ActivityTerrainPacket:
    activity_regions: list[dict[str, Any]]
    terrain_peaks: list[dict[str, Any]]
    tension_points: list[dict[str, Any]]
    prediction_error_hotspots: list[dict[str, Any]]
    activity_attractors: list[dict[str, Any]]
    low_friction_paths: list[dict[str, Any]]
    pressure_readout: dict[str, Any]
    evidence_refs: list[dict[str, Any]]
    model_hypotheses: list[dict[str, Any]]
    task_report_created: bool = False
    evidence_drives_attractor: bool = False

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def build_activity_terrain_packet(
    state: Any,
    *,
    prediction_error: PredictionErrorReport | None = None,
    attractor: AttractorCandidate | None = None,
    path_report: LowEnergyPathReport | None = None,
    pressure: ActivityPressureReadout | None = None,
    evidence_refs: list[EvidenceRef] | None = None,
    model_hypotheses: list[dict[str, Any]] | None = None,
) -> ActivityTerrainPacket:
    builder = TerrainBuilder()
    terrain_v2 = builder.build(
        state,
        cell_evidence_map=getattr(state, "cell_evidence_map", None),
        evidence_store=getattr(state, "evidence_store", None),
        attractors=[attractor] if attractor is not None else None,
        low_friction_paths=[path_report] if path_report is not None else None,
        prediction_errors=[prediction_error] if prediction_error is not None else None,
    )
    if terrain_v2.current_focus or terrain_v2.detected_patterns or terrain_v2.predictions_errors:
        return ActivityTerrainPacket(
            activity_regions=terrain_v2.current_focus,
            terrain_peaks=[],
            tension_points=[],
            prediction_error_hotspots=terrain_v2.predictions_errors,
            activity_attractors=terrain_v2.detected_patterns,
            low_friction_paths=[],
            pressure_readout=asdict(pressure) if pressure is not None else {},
            evidence_refs=[],
            model_hypotheses=model_hypotheses or [],
            task_report_created=False,
            evidence_drives_attractor=terrain_v2.evidence_coverage > 0.0,
        )

    activation = _tensor(_read(state, "A", []))
    energy = _tensor(_read(state, "E", torch.zeros_like(activation)))
    regions = active_region_from_state(state, top_k=min(8, max(1, int(activation.numel()))))
    peaks = _top_cells(energy, limit=5)
    tension = _top_cells(_tensor(_read(state, "P", torch.zeros_like(activation))), limit=5)
    error_hotspots = []
    if prediction_error is not None:
        error_hotspots = _top_cells(prediction_error.local_error_hotspot, limit=5)

    return ActivityTerrainPacket(
        activity_regions=[{"cells": list(regions), "cell_count": len(regions)}],
        terrain_peaks=peaks,
        tension_points=tension,
        prediction_error_hotspots=error_hotspots,
        activity_attractors=[_attractor_dict(attractor)] if attractor is not None else [],
        low_friction_paths=[_path_dict(path_report)] if path_report is not None else [],
        pressure_readout=asdict(pressure) if pressure is not None else {},
        evidence_refs=[ref.to_dict() for ref in (evidence_refs or [])],
        model_hypotheses=model_hypotheses or [],
        task_report_created=False,
        evidence_drives_attractor=False,
    )


def write_packet(packet: ActivityTerrainPacket, packet_path: Path, report_path: Path) -> dict[str, Any]:
    packet_path.parent.mkdir(parents=True, exist_ok=True)
    packet_path.write_text(json.dumps(packet.to_dict(), indent=2, sort_keys=True) + "\n", encoding="utf-8")
    report = {
        "activity_terrain_packet_created": True,
        "activity_regions_count": len(packet.activity_regions),
        "pressure_readout_created": bool(packet.pressure_readout),
        "evidence_refs_count": len(packet.evidence_refs),
        "task_report_created": packet.task_report_created,
        "evidence_drives_attractor": packet.evidence_drives_attractor,
        "packet_path": str(packet_path),
    }
    report_path.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return report


def _read(state: Any, name: str, default: Any) -> Any:
    if isinstance(state, dict):
        return state.get(name, default)
    return getattr(state, name, default)


def _tensor(value: Any) -> torch.Tensor:
    if isinstance(value, torch.Tensor):
        return value.detach().clone().to(dtype=torch.float32)
    return torch.as_tensor(value, dtype=torch.float32)


def _top_cells(values: torch.Tensor, *, limit: int) -> list[dict[str, Any]]:
    if values.numel() == 0:
        return []
    limit = max(1, min(limit, int(values.numel())))
    top_values, top_indices = torch.topk(values, limit)
    return [
        {"cell": int(idx), "value": float(value)}
        for idx, value in zip(top_indices.tolist(), top_values.tolist())
        if float(value) > 0.0
    ]


def _attractor_dict(attractor: AttractorCandidate) -> dict[str, Any]:
    return {
        "attractor_id": attractor.attractor_id,
        "basin_region": list(attractor.basin_region),
        "trajectory_variance_before": attractor.trajectory_variance_before,
        "trajectory_variance_after": attractor.trajectory_variance_after,
        "basin_stability": attractor.basin_stability,
        "observations": attractor.observations,
    }


def _path_dict(path: LowEnergyPathReport) -> dict[str, Any]:
    return {
        "path": [list(region) for region in path.path],
        "path_energy_before": path.path_energy_before,
        "path_energy_after": path.path_energy_after,
        "path_depth_before": path.path_depth_before,
        "path_depth_after": path.path_depth_after,
    }
