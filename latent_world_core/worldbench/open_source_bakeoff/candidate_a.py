from __future__ import annotations

import hashlib
import json
import time
from datetime import datetime, timezone
from typing import Any

import torch

from latent_world_core import LatentWorld, WorldConfig
from latent_world_core.encoding import DisturbanceVector, EncoderProvider, encode_activity_signal, inject_disturbance
from latent_world_core.signals import ActivitySignal


CANDIDATE_ID = "candidate_a"
DISPLAY_NAME = "Candidate A: Cozmio Field Prototype"
CHANNEL_KEYS = ("energy", "activation", "prediction_error", "stability", "context_persistence", "drift")


class CandidateAInputError(ValueError):
    pass


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def canonical_hash(value: Any) -> str:
    data = json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)
    return "sha256:" + hashlib.sha256(data.encode("utf-8")).hexdigest()


def _round_float(value: Any) -> float:
    return round(float(value), 6)


def _float_list(values: Any) -> list[float]:
    if isinstance(values, torch.Tensor):
        raw = values.detach().cpu().flatten().tolist()
    else:
        raw = list(values or [])
    return [_round_float(value) for value in raw]


def _nested_has_leak(value: Any) -> bool:
    if isinstance(value, dict):
        for key, child in value.items():
            lowered = str(key).lower()
            if lowered == "state_t1" or "gold" in lowered:
                return True
            if _nested_has_leak(child):
                return True
        return False
    if isinstance(value, list):
        return any(_nested_has_leak(item) for item in value)
    if isinstance(value, str):
        lowered = value.lower().replace("\\", "/")
        return "prediction_error_trace" in lowered or "/gold/" in lowered
    return False


def assert_sealed_candidate_input(sample_input: dict[str, Any]) -> None:
    if _nested_has_leak(sample_input):
        raise CandidateAInputError("Candidate A received non-sealed future or gold reference")


def _channel_mapping(state: dict[str, Any]) -> dict[str, Any]:
    if not isinstance(state, dict):
        raise CandidateAInputError("state_t must be an object")
    if isinstance(state.get("channel_values"), dict):
        return dict(state["channel_values"])
    if isinstance(state.get("values"), dict):
        return dict(state["values"])
    channels = state.get("channels")
    if isinstance(channels, dict):
        return dict(channels)
    return state


def load_canonical_state(state: dict[str, Any]) -> dict[str, list[float]]:
    mapping = _channel_mapping(state)
    channels: dict[str, list[float]] = {}
    for name in CHANNEL_KEYS:
        if name not in mapping:
            raise CandidateAInputError(f"state_t missing channel {name}")
        values = _float_list(mapping[name])
        if not values:
            raise CandidateAInputError(f"state_t channel {name} is empty")
        channels[name] = values
    cell_counts = {len(values) for values in channels.values()}
    if len(cell_counts) != 1:
        raise CandidateAInputError("state_t channel lengths do not match")
    return channels


def serialize_channels(channels: dict[str, list[float]], *, tick: int, projection: str = "full_field_v1") -> dict[str, Any]:
    cells = len(channels[CHANNEL_KEYS[0]])
    payload = {
        "projection": projection,
        "channels": list(CHANNEL_KEYS),
        "cells": cells,
        "tick": int(tick),
    }
    for key in CHANNEL_KEYS:
        payload[key] = [_round_float(value) for value in channels[key]]
    payload["state_hash"] = canonical_hash({key: payload[key] for key in CHANNEL_KEYS})
    return payload


def serialize_world_state(world: LatentWorld, projection: str = "full_field_v1") -> dict[str, Any]:
    field = world.field
    channels = {
        "energy": _float_list(field.E),
        "activation": _float_list(field.A),
        "prediction_error": _float_list(field.P),
        "stability": _float_list(field.S),
        "context_persistence": _float_list(field.C),
        "drift": _float_list(field.Dg),
    }
    return serialize_channels(channels, tick=int(world.t), projection=projection)


def world_from_state(state: dict[str, Any], *, seed: int) -> LatentWorld:
    channels = load_canonical_state(state)
    cells = len(channels[CHANNEL_KEYS[0]])
    world = LatentWorld(WorldConfig(cells=cells, seed=seed))
    field = world.field
    field.E = torch.tensor(channels["energy"], dtype=world.config.dtype, device=world.config.device)
    field.A = torch.tensor(channels["activation"], dtype=world.config.dtype, device=world.config.device)
    field.P = torch.tensor(channels["prediction_error"], dtype=world.config.dtype, device=world.config.device)
    field.S = torch.tensor(channels["stability"], dtype=world.config.dtype, device=world.config.device)
    field.C = torch.tensor(channels["context_persistence"], dtype=world.config.dtype, device=world.config.device)
    field.Dg = torch.tensor(channels["drift"], dtype=world.config.dtype, device=world.config.device)
    field.t = int(state.get("tick", 0) or 0)
    return world


def _observation_payload(observation: dict[str, Any]) -> dict[str, Any]:
    payload = observation.get("raw_payload")
    return payload if isinstance(payload, dict) else {}


def activity_signal_from_sample(sample_input: dict[str, Any]) -> ActivitySignal:
    observation = sample_input.get("observation_t")
    if not isinstance(observation, dict):
        observation = {}
    payload = _observation_payload(observation)
    return ActivitySignal(
        signal_id=str(observation.get("raw_activity_ref") or observation.get("record_id") or sample_input.get("transition_id", "")),
        timestamp=str(sample_input.get("timestamps", {}).get("source_timestamp") or observation.get("timestamp") or ""),
        source_type=str(observation.get("source_type") or payload.get("source_type") or "external_activity"),
        source_ref=str(observation.get("raw_activity_ref") or observation.get("source_ref") or sample_input.get("transition_id", "")),
        text=str(observation.get("raw_text_or_event_payload", "")),
        event_type=str(payload.get("event_type") or observation.get("source_type") or "external_activity"),
        app_name=str(payload.get("app_name") or payload.get("process_name") or ""),
        window_title=str(payload.get("window_title") or ""),
        metadata={
            "transition_id": sample_input.get("transition_id", ""),
            "ingest_sequence": sample_input.get("timestamps", {}).get("ingest_sequence", 0),
            "arrival_order": sample_input.get("timestamps", {}).get("arrival_order", 0),
        },
    )


def _inline_vector(disturbance: dict[str, Any]) -> list[float] | None:
    for key in ("input_vector", "input_vector_inline", "vector", "z", "values"):
        values = disturbance.get(key)
        if isinstance(values, list) and values:
            return _float_list(values)
    return None


def disturbance_from_sample(sample_input: dict[str, Any], provider: EncoderProvider) -> DisturbanceVector:
    disturbance = sample_input.get("disturbance_t")
    if not isinstance(disturbance, dict):
        disturbance = {}
    vector = _inline_vector(disturbance)
    if vector is not None and len(vector) == 128 and any(abs(value) > 0.0 for value in vector):
        return DisturbanceVector(
            z=torch.tensor(vector, dtype=torch.float32),
            strength=1.0,
            source_ref=str(disturbance.get("source_ref") or sample_input.get("transition_id", "")),
            encoder_name=str(disturbance.get("encoder_ref") or "sealed_inline_vector"),
            raw_dim=len(vector),
            projected_dim=128,
            source={"transition_id": sample_input.get("transition_id", "")},
            provenance={"vector_source": "candidate_input_inline"},
            modality_mix={"mechanical_event": 1.0},
            confidence=1.0,
        )
    return encode_activity_signal(activity_signal_from_sample(sample_input), provider)


class CandidateA:
    candidate_id = CANDIDATE_ID
    display_name = DISPLAY_NAME

    def __init__(self, config: dict[str, Any] | None = None, *, seed: int = 17) -> None:
        self.seed = int(seed)
        self.config = dict(config or {})
        self.provider = EncoderProvider()

    def metadata(self) -> dict[str, Any]:
        return {
            "candidate_id": self.candidate_id,
            "display_name": self.display_name,
            "available": True,
            "adapter": "cozmio_field_prototype",
            "protocol": "sealed_candidate_predict_1_step",
            "zero_shot_dynamics": True,
            "component_ablations": {
                "pressure": "available_in_field_dynamics",
                "plasticity": "available_in_field_dynamics",
                "attractor_detector": "not_used_for_prediction",
                "encoder_fusion": "available_through_activity_encoder",
            },
        }

    def fit(
        self,
        train: list[dict[str, Any]],
        validation: list[dict[str, Any]] | None = None,
        config: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        for sample in list(train or []) + list(validation or []):
            assert_sealed_candidate_input(sample)
        return {
            "candidate_id": self.candidate_id,
            "display_name": self.display_name,
            "status": "zero_shot",
            "train_samples_seen": len(train or []),
            "validation_samples_seen": len(validation or []),
            "adapted_parameters": 0,
            "created_at": now_iso(),
        }

    def predict_1_step(self, sample_input: dict[str, Any]) -> dict[str, Any]:
        started = time.perf_counter()
        assert_sealed_candidate_input(sample_input)
        state_t = sample_input.get("state_t")
        if not isinstance(state_t, dict):
            raise CandidateAInputError("sample_input missing state_t")
        world = world_from_state(state_t, seed=self.seed)
        disturbance = disturbance_from_sample(sample_input, self.provider)
        injection = inject_disturbance(world, disturbance)
        metrics = world.tick()
        state_pred = serialize_world_state(world, projection=str(state_t.get("projection") or "full_field_v1"))
        return {
            "candidate_id": self.candidate_id,
            "transition_id": str(sample_input.get("transition_id", "")),
            "state_pred": state_pred,
            "prediction_hash": canonical_hash(state_pred),
            "diagnostics": {
                "display_name": self.display_name,
                "source": "sealed_candidate_input",
                "affected_cells": int(getattr(injection, "affected_cells", 0)),
                "center_cell": int(getattr(injection, "center_cell", -1)),
                "active_after": int(getattr(getattr(metrics, "propagation", None), "active_after", 0)),
                "elapsed_ms": round((time.perf_counter() - started) * 1000.0, 3),
            },
            "created_at": now_iso(),
        }

    def rollout_k(
        self,
        initial_state: dict[str, Any],
        disturbances: list[dict[str, Any]],
        observations: list[dict[str, Any]],
        k: int,
    ) -> list[dict[str, Any]]:
        current_state = initial_state
        predictions: list[dict[str, Any]] = []
        for idx in range(max(0, int(k))):
            sample = {
                "transition_id": f"rollout:{idx}",
                "state_t": current_state,
                "disturbance_t": disturbances[idx] if idx < len(disturbances) else {},
                "observation_t": observations[idx] if idx < len(observations) else {},
                "timestamps": {},
            }
            prediction = self.predict_1_step(sample)
            predictions.append(prediction)
            current_state = prediction["state_pred"]
        return predictions


def create_candidate(seed: int = 17, config: dict[str, Any] | None = None) -> CandidateA:
    return CandidateA(config=config, seed=seed)
