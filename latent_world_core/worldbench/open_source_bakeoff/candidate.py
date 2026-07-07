from __future__ import annotations

import hashlib
import json
import math
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Iterable, Protocol, runtime_checkable


CHANNELS: tuple[str, ...] = (
    "energy",
    "activation",
    "prediction_error",
    "stability",
    "context_persistence",
    "drift",
)
CELL_COUNT = 10000
SCHEMA_VERSION = "cozmio_bakeoff_prediction_v1"


class StateShapeError(ValueError):
    pass


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def canonical_json(value: Any) -> str:
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def stable_hash(value: Any) -> str:
    return "sha256:" + hashlib.sha256(canonical_json(value).encode("utf-8")).hexdigest()


def read_jsonl(path: Path) -> list[dict[str, Any]]:
    records: list[dict[str, Any]] = []
    with path.open("r", encoding="utf-8") as handle:
        for line_number, line in enumerate(handle, start=1):
            text = line.strip()
            if not text:
                continue
            data = json.loads(text)
            if not isinstance(data, dict):
                raise ValueError(f"{path}:{line_number} must contain a JSON object")
            records.append(data)
    return records


def write_jsonl(path: Path, records: Iterable[dict[str, Any]]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        for record in records:
            handle.write(canonical_json(record))
            handle.write("\n")


def write_json(path: Path, data: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(data, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")


def unwrap_state(value: Any) -> dict[str, Any]:
    if not isinstance(value, dict):
        raise StateShapeError("state must be a JSON object")
    for key in ("state_pred", "state", "canonical_state"):
        nested = value.get(key)
        if isinstance(nested, dict):
            return nested
    state_ref = value.get("state_ref")
    if isinstance(state_ref, str) and state_ref and not any(channel in value for channel in CHANNELS):
        path = Path(state_ref)
        if path.exists():
            with path.open("r", encoding="utf-8") as handle:
                loaded = json.load(handle)
            if isinstance(loaded, dict):
                return loaded
    return value


def state_from_record(record: dict[str, Any], *keys: str) -> dict[str, Any]:
    for key in keys:
        value = record.get(key)
        if isinstance(value, dict):
            return unwrap_state(value)
    return unwrap_state(record)


def _channel_values(state: dict[str, Any], channel: str) -> Any:
    if channel in state:
        return state[channel]
    values = state.get("values")
    if isinstance(values, dict) and channel in values:
        return values[channel]
    channel_map = state.get("channel_values")
    if isinstance(channel_map, dict) and channel in channel_map:
        return channel_map[channel]
    return None


def validate_state_shape(state: dict[str, Any]) -> dict[str, list[float]]:
    source = unwrap_state(state)
    cells = int(source.get("cells", CELL_COUNT))
    if cells != CELL_COUNT:
        raise StateShapeError(f"cells must be {CELL_COUNT}, got {cells}")
    result: dict[str, list[float]] = {}
    for channel in CHANNELS:
        values = _channel_values(source, channel)
        if not isinstance(values, list):
            raise StateShapeError(f"missing channel {channel}")
        if len(values) != CELL_COUNT:
            raise StateShapeError(f"{channel} length must be {CELL_COUNT}, got {len(values)}")
        floats: list[float] = []
        for index, value in enumerate(values):
            number = float(value)
            if not math.isfinite(number):
                raise StateShapeError(f"{channel}[{index}] is not finite")
            floats.append(number)
        result[channel] = floats
    return result


def canonical_state(state: dict[str, Any]) -> dict[str, Any]:
    values = validate_state_shape(state)
    packed: dict[str, Any] = {"cells": CELL_COUNT, "channels": list(CHANNELS)}
    for channel in CHANNELS:
        packed[channel] = [round(value, 6) for value in values[channel]]
    return packed


def state_hash(state: dict[str, Any]) -> str:
    return stable_hash(canonical_state(state))


def state_zero() -> dict[str, Any]:
    return {"cells": CELL_COUNT, "channels": list(CHANNELS), **{channel: [0.0] * CELL_COUNT for channel in CHANNELS}}


def state_add(a: dict[str, Any], b: dict[str, Any]) -> dict[str, Any]:
    av = validate_state_shape(a)
    bv = validate_state_shape(b)
    return {
        "cells": CELL_COUNT,
        "channels": list(CHANNELS),
        **{channel: [x + y for x, y in zip(av[channel], bv[channel])] for channel in CHANNELS},
    }


def state_sub(a: dict[str, Any], b: dict[str, Any]) -> dict[str, Any]:
    av = validate_state_shape(a)
    bv = validate_state_shape(b)
    return {
        "cells": CELL_COUNT,
        "channels": list(CHANNELS),
        **{channel: [x - y for x, y in zip(av[channel], bv[channel])] for channel in CHANNELS},
    }


def state_scale(state: dict[str, Any], scale: float) -> dict[str, Any]:
    values = validate_state_shape(state)
    return {
        "cells": CELL_COUNT,
        "channels": list(CHANNELS),
        **{channel: [value * scale for value in values[channel]] for channel in CHANNELS},
    }


def mean_state(states: list[dict[str, Any]]) -> dict[str, Any] | None:
    if not states:
        return None
    total = state_zero()
    for state in states:
        total = state_add(total, state)
    return state_scale(total, 1.0 / len(states))


def make_prediction_record(
    candidate_id: str,
    transition_id: str,
    state_pred: dict[str, Any],
    diagnostics: dict[str, Any] | None = None,
) -> dict[str, Any]:
    packed = canonical_state(state_pred)
    return {
        "schema_version": SCHEMA_VERSION,
        "candidate_id": candidate_id,
        "transition_id": transition_id,
        "state_pred": packed,
        "prediction_hash": state_hash(packed),
        "diagnostics": diagnostics or {},
        "created_at": now_iso(),
    }


@runtime_checkable
class Candidate(Protocol):
    candidate_id: str

    def fit(
        self,
        train: Iterable[dict[str, Any]],
        validation: Iterable[dict[str, Any]] | None = None,
        config: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        ...

    def predict_1_step(self, sample_input: dict[str, Any]) -> dict[str, Any]:
        ...

    def rollout_k(
        self,
        initial_state: dict[str, Any],
        disturbances: Iterable[dict[str, Any]],
        observations: Iterable[dict[str, Any]],
        k: int,
    ) -> list[dict[str, Any]]:
        ...

    def metadata(self) -> dict[str, Any]:
        ...


class UnavailableCandidate:
    def __init__(self, candidate_id: str, reason: str) -> None:
        self.candidate_id = candidate_id
        self.reason = reason

    def fit(
        self,
        train: Iterable[dict[str, Any]],
        validation: Iterable[dict[str, Any]] | None = None,
        config: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        return {"candidate_id": self.candidate_id, "available": False, "failure": self.reason}

    def predict_1_step(self, sample_input: dict[str, Any]) -> dict[str, Any]:
        raise RuntimeError(self.reason)

    def rollout_k(
        self,
        initial_state: dict[str, Any],
        disturbances: Iterable[dict[str, Any]],
        observations: Iterable[dict[str, Any]],
        k: int,
    ) -> list[dict[str, Any]]:
        raise RuntimeError(self.reason)

    def metadata(self) -> dict[str, Any]:
        return {"candidate_id": self.candidate_id, "available": False, "failure": self.reason}
