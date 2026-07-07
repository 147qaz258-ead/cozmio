from __future__ import annotations

import math
from collections import defaultdict
from typing import Any, Iterable

from .candidate import (
    CHANNELS,
    Candidate,
    make_prediction_record,
    mean_state,
    stable_hash,
    state_add,
    state_from_record,
    state_hash,
    state_scale,
    state_sub,
    validate_state_shape,
)


def transition_id(sample: dict[str, Any]) -> str:
    return str(sample.get("transition_id") or sample.get("id") or sample.get("tick_t") or "")


def source_type(sample: dict[str, Any]) -> str:
    observation = sample.get("observation_t", {})
    if isinstance(observation, dict):
        return str(observation.get("source_type", ""))
    return ""


def text_length_bucket(sample: dict[str, Any]) -> str:
    observation = sample.get("observation_t", {})
    text = ""
    if isinstance(observation, dict):
        text = str(observation.get("raw_text_or_event_payload", ""))
    length = len(text)
    if length == 0:
        return "len_0"
    if length == 1:
        return "len_1"
    if length <= 8:
        return "len_2_8"
    if length <= 64:
        return "len_9_64"
    return "len_65_plus"


def timestamp_gap_bucket(sample: dict[str, Any]) -> str:
    timestamps = sample.get("timestamps", {})
    raw = None
    if isinstance(timestamps, dict):
        raw = timestamps.get("timestamp_gap_ms") or timestamps.get("source_gap_ms")
    try:
        gap = abs(float(raw))
    except (TypeError, ValueError):
        return "gap_unknown"
    if gap <= 1000:
        return "gap_0_1s"
    if gap <= 10000:
        return "gap_1_10s"
    if gap <= 60000:
        return "gap_10_60s"
    return "gap_60s_plus"


def disturbance_bucket(sample: dict[str, Any]) -> str:
    disturbance = sample.get("disturbance_t", {})
    if not isinstance(disturbance, dict):
        return "disturbance_none"
    dimension = disturbance.get("dimension", "")
    vector_ref = disturbance.get("input_vector_ref") or disturbance.get("vector_ref") or ""
    injection = disturbance.get("injection", {})
    center = ""
    if isinstance(injection, dict) and injection.get("center_cell") is not None:
        center = f":center_{int(injection['center_cell']) // 1000}"
    return f"dim_{dimension}:vec_{stable_hash(str(vector_ref))[-8:]}{center}"


def channel_stats(state: dict[str, Any]) -> tuple[float, ...]:
    values = validate_state_shape(state)
    stats: list[float] = []
    for channel in CHANNELS:
        data = values[channel]
        total = sum(data)
        max_value = max(data)
        active = sum(1 for value in data if abs(value) > 1e-9)
        stats.extend([round(total, 3), round(max_value, 3), round(active / len(data), 4)])
    return tuple(stats)


def top_index_bucket(state: dict[str, Any], channel: str) -> str:
    values = validate_state_shape(state)[channel]
    best_index = max(range(len(values)), key=values.__getitem__)
    return f"{channel}_{best_index // 250}"


def markov_key(sample: dict[str, Any], coarse: bool = False) -> tuple[Any, ...]:
    state = state_from_record(sample, "state_t")
    if coarse:
        return (
            source_type(sample),
            text_length_bucket(sample),
            timestamp_gap_bucket(sample),
            top_index_bucket(state, "energy"),
            top_index_bucket(state, "activation"),
        )
    return (
        source_type(sample),
        text_length_bucket(sample),
        timestamp_gap_bucket(sample),
        disturbance_bucket(sample),
        top_index_bucket(state, "energy"),
        top_index_bucket(state, "activation"),
        channel_stats(state),
    )


def target_state(sample: dict[str, Any]) -> dict[str, Any] | None:
    for key in ("state_t1", "target_state", "next_state"):
        if isinstance(sample.get(key), dict):
            return state_from_record(sample, key)
    return None


def state_sketch(sample: dict[str, Any]) -> tuple[float, ...]:
    state = state_from_record(sample, "state_t")
    values = validate_state_shape(state)
    sketch: list[float] = []
    for channel in CHANNELS:
        data = values[channel]
        stride = max(len(data) // 32, 1)
        for start in range(0, len(data), stride):
            bucket = data[start:start + stride]
            if len(sketch) >= 32 * len(CHANNELS):
                break
            sketch.append(sum(bucket) / max(len(bucket), 1))
    sketch.extend([
        float(len(source_type(sample))),
        float(len(text_length_bucket(sample))),
        float(len(timestamp_gap_bucket(sample))),
    ])
    return tuple(round(value, 6) for value in sketch)


class PersistenceCandidate:
    candidate_id = "persistence"

    def fit(
        self,
        train: Iterable[dict[str, Any]],
        validation: Iterable[dict[str, Any]] | None = None,
        config: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        return {"candidate_id": self.candidate_id, "train_records_seen": sum(1 for _ in train), "uses_train_targets": False}

    def predict_1_step(self, sample_input: dict[str, Any]) -> dict[str, Any]:
        state = state_from_record(sample_input, "state_t")
        return make_prediction_record(
            self.candidate_id,
            transition_id(sample_input),
            state,
            {"method": "copy_state_t", "candidate_reported_score": None},
        )

    def rollout_k(
        self,
        initial_state: dict[str, Any],
        disturbances: Iterable[dict[str, Any]],
        observations: Iterable[dict[str, Any]],
        k: int,
    ) -> list[dict[str, Any]]:
        return [
            make_prediction_record(self.candidate_id, f"rollout:{index + 1}", initial_state, {"method": "copy_previous"})
            for index in range(max(k, 0))
        ]

    def metadata(self) -> dict[str, Any]:
        return {"candidate_id": self.candidate_id, "display_name": "Persistence", "available": True}


class MarkovWindowCandidate:
    candidate_id = "markov"

    def __init__(self) -> None:
        self._exact: dict[tuple[Any, ...], dict[str, Any]] = {}
        self._coarse: dict[tuple[Any, ...], dict[str, Any]] = {}
        self._global_delta: dict[str, Any] | None = None

    def fit(
        self,
        train: Iterable[dict[str, Any]],
        validation: Iterable[dict[str, Any]] | None = None,
        config: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        exact: dict[tuple[Any, ...], list[dict[str, Any]]] = defaultdict(list)
        coarse: dict[tuple[Any, ...], list[dict[str, Any]]] = defaultdict(list)
        all_deltas: list[dict[str, Any]] = []
        seen = 0
        with_targets = 0
        for sample in train:
            seen += 1
            target = target_state(sample)
            if target is None:
                continue
            with_targets += 1
            current = state_from_record(sample, "state_t")
            delta = state_sub(target, current)
            exact[markov_key(sample, coarse=False)].append(delta)
            coarse[markov_key(sample, coarse=True)].append(delta)
            all_deltas.append(delta)
        self._exact = {key: mean for key, values in exact.items() if (mean := mean_state(values)) is not None}
        self._coarse = {key: mean for key, values in coarse.items() if (mean := mean_state(values)) is not None}
        self._global_delta = mean_state(all_deltas)
        return {
            "candidate_id": self.candidate_id,
            "train_records_seen": seen,
            "train_records_with_targets": with_targets,
            "exact_key_count": len(self._exact),
            "coarse_key_count": len(self._coarse),
        }

    def predict_1_step(self, sample_input: dict[str, Any]) -> dict[str, Any]:
        current = state_from_record(sample_input, "state_t")
        delta = self._exact.get(markov_key(sample_input, False))
        level = "exact"
        if delta is None:
            delta = self._coarse.get(markov_key(sample_input, True))
            level = "coarse"
        if delta is None:
            delta = self._global_delta
            level = "global_delta"
        if delta is None:
            return make_prediction_record(self.candidate_id, transition_id(sample_input), current, {"fallback": "persistence"})
        pred = state_add(current, delta)
        return make_prediction_record(self.candidate_id, transition_id(sample_input), pred, {"key_level": level})

    def rollout_k(
        self,
        initial_state: dict[str, Any],
        disturbances: Iterable[dict[str, Any]],
        observations: Iterable[dict[str, Any]],
        k: int,
    ) -> list[dict[str, Any]]:
        state = initial_state
        records = []
        for index in range(max(k, 0)):
            sample = {"transition_id": f"rollout:{index + 1}", "state_t": state}
            record = self.predict_1_step(sample)
            records.append(record)
            state = record["state_pred"]
        return records

    def metadata(self) -> dict[str, Any]:
        return {"candidate_id": self.candidate_id, "display_name": "Markov/window", "available": True}


class NearestNeighborCandidate:
    candidate_id = "nearest"

    def __init__(self) -> None:
        self._items: list[tuple[tuple[float, ...], dict[str, Any], str]] = []

    def fit(
        self,
        train: Iterable[dict[str, Any]],
        validation: Iterable[dict[str, Any]] | None = None,
        config: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        seen = 0
        for sample in train:
            seen += 1
            target = target_state(sample)
            if target is None:
                continue
            self._items.append((state_sketch(sample), target, str(sample.get("transition_id", ""))))
        return {"candidate_id": self.candidate_id, "train_records_seen": seen, "stored_neighbors": len(self._items)}

    def predict_1_step(self, sample_input: dict[str, Any]) -> dict[str, Any]:
        current = state_from_record(sample_input, "state_t")
        if not self._items:
            return make_prediction_record(self.candidate_id, transition_id(sample_input), current, {"fallback": "persistence"})
        query = state_sketch(sample_input)
        best = min(self._items, key=lambda item: math.dist(query, item[0]))
        return make_prediction_record(
            self.candidate_id,
            transition_id(sample_input),
            best[1],
            {"neighbor_transition_id": best[2], "neighbor_state_hash": state_hash(best[1])},
        )

    def rollout_k(
        self,
        initial_state: dict[str, Any],
        disturbances: Iterable[dict[str, Any]],
        observations: Iterable[dict[str, Any]],
        k: int,
    ) -> list[dict[str, Any]]:
        state = initial_state
        records = []
        for index in range(max(k, 0)):
            sample = {"transition_id": f"rollout:{index + 1}", "state_t": state}
            record = self.predict_1_step(sample)
            records.append(record)
            state = record["state_pred"]
        return records

    def metadata(self) -> dict[str, Any]:
        return {"candidate_id": self.candidate_id, "display_name": "Nearest neighbor", "available": True}


BASELINE_CLASSES: dict[str, type[Candidate]] = {
    "persistence": PersistenceCandidate,
    "markov": MarkovWindowCandidate,
    "nearest": NearestNeighborCandidate,
}
