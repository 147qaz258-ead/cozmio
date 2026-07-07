from __future__ import annotations

import hashlib
import json
import math
from pathlib import Path
from typing import Any, Iterable, Mapping


HASH_PREFIX = "sha256:"
STATE_CHANNELS = (
    "energy",
    "activation",
    "prediction_error",
    "stability",
    "context_persistence",
    "drift",
)


def normalize_for_json(value: Any) -> Any:
    if isinstance(value, Mapping):
        return {str(key): normalize_for_json(value[key]) for key in sorted(value)}
    if isinstance(value, (list, tuple)):
        return [normalize_for_json(item) for item in value]
    if isinstance(value, float):
        if not math.isfinite(value):
            raise ValueError("non-finite float is not canonical")
        rounded = round(value, 8)
        return 0.0 if rounded == 0.0 else rounded
    if isinstance(value, (str, int, bool)) or value is None:
        return value
    return str(value)


def canonical_json_bytes(value: Any) -> bytes:
    normalized = normalize_for_json(value)
    return json.dumps(
        normalized,
        ensure_ascii=False,
        sort_keys=True,
        separators=(",", ":"),
    ).encode("utf-8")


def sha256_bytes(data: bytes) -> str:
    return f"{HASH_PREFIX}{hashlib.sha256(data).hexdigest()}"


def sha256_json(value: Any) -> str:
    return sha256_bytes(canonical_json_bytes(value))


def file_sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return f"{HASH_PREFIX}{digest.hexdigest()}"


def canonical_float_array_hash(values: Iterable[Any]) -> str:
    normalized = []
    for value in values:
        number = float(value)
        if not math.isfinite(number):
            raise ValueError("non-finite float in state channel")
        rounded = round(number, 8)
        normalized.append(0.0 if rounded == 0.0 else rounded)
    return sha256_json(normalized)


def canonical_state_hash(snapshot: Mapping[str, Any]) -> tuple[str, dict[str, str]]:
    channel_hashes: dict[str, str] = {}
    for channel in STATE_CHANNELS:
        values = snapshot.get(channel)
        if not isinstance(values, list):
            raise ValueError(f"state snapshot missing channel {channel}")
        channel_hashes[channel] = canonical_float_array_hash(values)
    state_hash = sha256_json(
        {
            "channels": list(STATE_CHANNELS),
            "channel_hashes": channel_hashes,
            "cells": snapshot.get("cells"),
            "projection": "full_field_v1",
        }
    )
    return state_hash, channel_hashes


def without_keys(value: Mapping[str, Any], blocked: set[str]) -> dict[str, Any]:
    return {key: item for key, item in value.items() if key not in blocked}
