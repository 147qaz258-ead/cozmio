from __future__ import annotations

from dataclasses import dataclass, field
from math import sqrt
from typing import Any, Iterable, Mapping, Sequence

import torch


Region = tuple[int, ...]
TransitionKey = tuple[Region, Region]


@dataclass
class TransitionStats:
    count: int = 0
    transition_energy: float = 0.0
    transition_stability: float = 0.0
    failed_count: int = 0
    path_energy: float = 1.0
    path_depth: float = 0.0


@dataclass
class TransitionRecord:
    source: Region
    target: Region
    transition_count: int
    transition_energy: float
    transition_stability: float


@dataclass
class PredictedNextState:
    source_region: Region
    next_active_region: Region
    next_energy_distribution: torch.Tensor
    confidence: float
    transition_key: TransitionKey | None = None


@dataclass
class PredictionErrorReport:
    predicted_region: Region
    actual_region: Region
    local_error_hotspot: torch.Tensor
    global_error_score: float
    overlap_score: float
    failed_transition_key: TransitionKey | None

    @property
    def prediction_error_spike(self) -> bool:
        return self.global_error_score > 0.35


@dataclass
class AttractorCandidate:
    attractor_id: str
    basin_region: Region
    trajectory_variance_before: float
    trajectory_variance_after: float
    basin_stability: float
    observations: int


@dataclass
class LowEnergyPathReport:
    path: tuple[Region, ...]
    path_energy_before: float
    path_energy_after: float
    path_depth_before: float
    path_depth_after: float


@dataclass
class RolloutCandidate:
    action_id: str
    expected_delta: torch.Tensor
    expected_error: float
    expected_energy: float
    confidence: float


def _read_value(state: Any, name: str, default: Any = None) -> Any:
    if isinstance(state, Mapping):
        return state.get(name, default)
    return getattr(state, name, default)


def _write_value(state: Any, name: str, value: Any) -> None:
    if isinstance(state, dict):
        state[name] = value
        return
    setattr(state, name, value)


def _as_tensor(value: Any, *, dtype: torch.dtype = torch.float32) -> torch.Tensor:
    if isinstance(value, torch.Tensor):
        return value.detach().clone().to(dtype=dtype)
    return torch.as_tensor(value, dtype=dtype)


def _empty_energy(cell_count: int) -> torch.Tensor:
    return torch.zeros(cell_count, dtype=torch.float32)


def active_region_from_state(
    state: Any,
    *,
    top_k: int = 8,
    activation_floor: float = 1e-6,
) -> Region:
    activation = _as_tensor(_read_value(state, "A", []))
    if activation.numel() == 0:
        return ()
    top_k = max(1, min(int(top_k), int(activation.numel())))
    values, indices = torch.topk(activation, top_k)
    kept = indices[values > activation_floor].tolist()
    return tuple(sorted(int(i) for i in kept))


def region_center(region: Region) -> float:
    if not region:
        return 0.0
    return float(sum(region)) / float(len(region))


def region_variance(regions: Sequence[Region]) -> float:
    centers = [region_center(region) for region in regions if region]
    if len(centers) < 2:
        return 0.0
    mean = sum(centers) / len(centers)
    return sum((center - mean) ** 2 for center in centers) / len(centers)


class TransitionTrace:
    def __init__(self, *, region_size: int = 8, history_limit: int = 256) -> None:
        self.region_size = region_size
        self.history_limit = history_limit
        self.history: list[Region] = []
        self.transitions: dict[TransitionKey, TransitionStats] = {}
        self.last_region: Region | None = None

    def observe_state(self, state: Any) -> Region:
        energy = _as_tensor(_read_value(state, "E", []))
        stability = _as_tensor(_read_value(state, "S", torch.zeros_like(energy)))
        region = active_region_from_state(state, top_k=self.region_size)
        self.observe_region(region, energy=energy, stability=stability)
        return region

    def observe_region(
        self,
        region: Iterable[int],
        *,
        energy: Any | None = None,
        stability: Any | None = None,
    ) -> Region:
        current = tuple(sorted(int(i) for i in region))
        if self.last_region is not None and current:
            key = (self.last_region, current)
            stats = self.transitions.setdefault(key, TransitionStats())
            stats.count += 1
            stats.transition_energy = _running_average(
                stats.transition_energy,
                _mean_at_indices(energy, current),
                stats.count,
            )
            stats.transition_stability = _running_average(
                stats.transition_stability,
                _mean_at_indices(stability, current),
                stats.count,
            )
            stats.path_energy = 1.0 / (1.0 + stats.count)
            stats.path_depth = sqrt(float(stats.count))
        self.history.append(current)
        if len(self.history) > self.history_limit:
            self.history = self.history[-self.history_limit :]
        self.last_region = current
        return current

    def best_transition_from(self, region: Region) -> tuple[TransitionKey, TransitionStats] | None:
        candidates = [
            (key, stats)
            for key, stats in self.transitions.items()
            if key[0] == region and stats.count > 0
        ]
        if not candidates:
            return None
        return max(candidates, key=lambda item: item[1].count + item[1].transition_stability)

    def transition_records(self) -> list[TransitionRecord]:
        records = []
        for (source, target), stats in self.transitions.items():
            records.append(
                TransitionRecord(
                    source=source,
                    target=target,
                    transition_count=stats.count,
                    transition_energy=stats.transition_energy,
                    transition_stability=stats.transition_stability,
                )
            )
        return records


def _running_average(current: float, new_value: float, count: int) -> float:
    if count <= 1:
        return float(new_value)
    return current + (float(new_value) - current) / float(count)


def _mean_at_indices(values: Any | None, indices: Region) -> float:
    if values is None or not indices:
        return 0.0
    tensor = _as_tensor(values)
    if tensor.numel() == 0:
        return 0.0
    valid = [idx for idx in indices if 0 <= idx < tensor.numel()]
    if not valid:
        return 0.0
    return float(tensor[torch.as_tensor(valid, dtype=torch.long)].mean().item())


class NextStatePredictor:
    def __init__(self, trace: TransitionTrace, *, cell_count: int | None = None) -> None:
        self.trace = trace
        self.cell_count = cell_count

    def predict(self, state_or_region: Any) -> PredictedNextState:
        if isinstance(state_or_region, tuple):
            source = state_or_region
            cell_count = self.cell_count or (max(source) + 1 if source else 0)
        else:
            source = active_region_from_state(state_or_region, top_k=self.trace.region_size)
            activation = _as_tensor(_read_value(state_or_region, "A", []))
            cell_count = self.cell_count or int(activation.numel())

        best = self.trace.best_transition_from(source)
        distribution = _empty_energy(cell_count)
        if best is None:
            return PredictedNextState(source, source, distribution, 0.0, None)

        key, stats = best
        target = key[1]
        for idx in target:
            if 0 <= idx < distribution.numel():
                distribution[idx] = max(stats.transition_energy, 1e-6)
        total = sum(s.count for (src, _), s in self.trace.transitions.items() if src == source)
        confidence = float(stats.count) / float(max(total, 1))
        return PredictedNextState(source, target, distribution, confidence, key)


class BaselineActivityPredictor(NextStatePredictor):
    """Non-trained transition-frequency predictor used by Stage 1 probes."""


class PredictionErrorCompiler:
    def compile(self, prediction: PredictedNextState, actual_state: Any) -> PredictionErrorReport:
        actual = active_region_from_state(actual_state, top_k=max(1, len(prediction.next_active_region)))
        cell_count = int(_as_tensor(_read_value(actual_state, "A", [])).numel())
        hotspot = _empty_energy(cell_count)
        predicted_set = set(prediction.next_active_region)
        actual_set = set(actual)
        overlap = len(predicted_set & actual_set) / float(max(len(predicted_set | actual_set), 1))
        missed = actual_set - predicted_set
        extra = predicted_set - actual_set
        for idx in missed | extra:
            if 0 <= idx < hotspot.numel():
                hotspot[idx] = 1.0
        global_error = 1.0 - overlap
        return PredictionErrorReport(
            predicted_region=prediction.next_active_region,
            actual_region=actual,
            local_error_hotspot=hotspot,
            global_error_score=global_error,
            overlap_score=overlap,
            failed_transition_key=prediction.transition_key if global_error > 0.0 else None,
        )


class ErrorWriteBack:
    def __init__(self, *, energy_gain: float = 0.25, failed_transition_decay: float = 0.8) -> None:
        self.energy_gain = energy_gain
        self.failed_transition_decay = failed_transition_decay

    def apply(self, state: Any, report: PredictionErrorReport, trace: TransitionTrace) -> None:
        energy = _as_tensor(_read_value(state, "E", []))
        prediction_error = _as_tensor(_read_value(state, "P", torch.zeros_like(energy)))
        if energy.numel() == 0:
            return
        hotspot = report.local_error_hotspot.to(dtype=energy.dtype)
        energy = energy + hotspot * self.energy_gain * report.global_error_score
        prediction_error = torch.maximum(prediction_error, hotspot * report.global_error_score)
        _write_value(state, "E", energy)
        _write_value(state, "P", prediction_error)
        if report.failed_transition_key in trace.transitions:
            stats = trace.transitions[report.failed_transition_key]
            stats.failed_count += 1
            stats.transition_stability *= self.failed_transition_decay
            stats.path_energy = min(1.0, stats.path_energy + 0.1 * stats.failed_count)


class AttractorDetector:
    def __init__(self, *, window: int = 6, variance_drop_ratio: float = 0.75) -> None:
        self.window = window
        self.variance_drop_ratio = variance_drop_ratio
        self.trajectories: list[list[Region]] = []

    def observe_trajectory(self, regions: Sequence[Region]) -> AttractorCandidate | None:
        clean = [tuple(region) for region in regions if region]
        if len(clean) < self.window:
            return None
        self.trajectories.append(clean)
        early = clean[: self.window]
        late = clean[-self.window :]
        before = region_variance(early)
        after = region_variance(late)
        if before <= 0.0 or after >= before * self.variance_drop_ratio:
            return None
        basin = _most_common_region(late)
        basin_stability = 1.0 - min(after / before, 1.0)
        return AttractorCandidate(
            attractor_id=f"attractor:{abs(hash(basin)) % 1_000_000}",
            basin_region=basin,
            trajectory_variance_before=before,
            trajectory_variance_after=after,
            basin_stability=basin_stability,
            observations=len(clean),
        )


def _most_common_region(regions: Sequence[Region]) -> Region:
    counts: dict[Region, int] = {}
    for region in regions:
        counts[region] = counts.get(region, 0) + 1
    return max(counts.items(), key=lambda item: item[1])[0]


class LowEnergyPath:
    def reinforce(self, trace: TransitionTrace, path: Sequence[Region]) -> LowEnergyPathReport:
        regions = tuple(tuple(region) for region in path if region)
        if len(regions) < 2:
            return LowEnergyPathReport(regions, 0.0, 0.0, 0.0, 0.0)
        before_energy = self.path_energy(trace, regions)
        before_depth = self.path_depth(trace, regions)
        for source, target in zip(regions, regions[1:]):
            stats = trace.transitions.setdefault((source, target), TransitionStats())
            stats.count += 1
            stats.path_energy = 1.0 / (1.0 + stats.count)
            stats.path_depth = sqrt(float(stats.count))
            stats.transition_stability = max(stats.transition_stability, stats.path_depth)
        return LowEnergyPathReport(
            path=regions,
            path_energy_before=before_energy,
            path_energy_after=self.path_energy(trace, regions),
            path_depth_before=before_depth,
            path_depth_after=self.path_depth(trace, regions),
        )

    def path_energy(self, trace: TransitionTrace, path: Sequence[Region]) -> float:
        energies = [
            trace.transitions[(source, target)].path_energy
            for source, target in zip(path, path[1:])
            if (source, target) in trace.transitions
        ]
        if not energies:
            return 1.0
        return float(sum(energies) / len(energies))

    def path_depth(self, trace: TransitionTrace, path: Sequence[Region]) -> float:
        depths = [
            trace.transitions[(source, target)].path_depth
            for source, target in zip(path, path[1:])
            if (source, target) in trace.transitions
        ]
        if not depths:
            return 0.0
        return float(sum(depths) / len(depths))


def action_conditioned_rollout(
    state: Any,
    candidate_deltas: Mapping[str, Any],
    *,
    base_prediction_error: float = 0.0,
) -> list[RolloutCandidate]:
    energy = _as_tensor(_read_value(state, "E", []))
    candidates: list[RolloutCandidate] = []
    for action_id, delta in candidate_deltas.items():
        delta_tensor = _as_tensor(delta)
        expected_energy = float((energy + delta_tensor[: energy.numel()]).clamp_min(0).mean().item())
        expected_error = max(0.0, float(base_prediction_error) + float(delta_tensor.abs().mean().item()) * 0.1)
        candidates.append(
            RolloutCandidate(
                action_id=str(action_id),
                expected_delta=delta_tensor,
                expected_error=expected_error,
                expected_energy=expected_energy,
                confidence=1.0 / (1.0 + expected_error + expected_energy),
            )
        )
    return sorted(candidates, key=lambda item: (item.expected_error, item.expected_energy))
