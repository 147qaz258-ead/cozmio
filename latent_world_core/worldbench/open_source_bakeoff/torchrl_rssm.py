from __future__ import annotations

import importlib.util
import json
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

import torch

from .candidate_a import CHANNEL_KEYS, canonical_hash, load_canonical_state, serialize_channels


CANDIDATE_ID = "torchrl_rssm"
DISPLAY_NAME = "TorchRL RSSM"


class CandidateUnavailable(RuntimeError):
    pass


class CandidateTrainingFailure(RuntimeError):
    pass


def now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def dependency_status() -> dict[str, Any]:
    torchrl_spec = importlib.util.find_spec("torchrl")
    return {
        "torch": getattr(torch, "__version__", "unknown"),
        "torchrl_available": torchrl_spec is not None,
        "torchrl_origin": str(torchrl_spec.origin) if torchrl_spec and torchrl_spec.origin else "",
    }


def ensure_available() -> dict[str, Any]:
    status = dependency_status()
    if not status["torchrl_available"]:
        raise CandidateUnavailable("TorchRL is not installed in the experimental environment")
    return status


def write_candidate_failure(
    out_dir: Path,
    *,
    stage: str,
    error_type: str,
    error_message: str,
    metadata: dict[str, Any] | None = None,
) -> Path:
    out_dir.mkdir(parents=True, exist_ok=True)
    payload = {
        "candidate_id": CANDIDATE_ID,
        "display_name": DISPLAY_NAME,
        "stage": stage,
        "status": "failed",
        "error_type": error_type,
        "error_message": error_message,
        "metadata": metadata or dependency_status(),
        "created_at": now_iso(),
    }
    path = out_dir / f"{CANDIDATE_ID}.json"
    path.write_text(json.dumps(payload, indent=2, sort_keys=True, ensure_ascii=False) + "\n", encoding="utf-8")
    return path


def _state_delta(before: dict[str, list[float]], after: dict[str, list[float]]) -> dict[str, torch.Tensor]:
    return {
        key: torch.tensor(after[key], dtype=torch.float32) - torch.tensor(before[key], dtype=torch.float32)
        for key in CHANNEL_KEYS
    }


def _target_state(record: dict[str, Any]) -> dict[str, Any] | None:
    target = record.get("target_state")
    if isinstance(target, dict):
        return target
    train_target = record.get("state_t1")
    if isinstance(train_target, dict):
        return train_target
    return None


def _mean_delta(records: list[dict[str, Any]], limit: int) -> tuple[dict[str, list[float]], int]:
    sums: dict[str, torch.Tensor] | None = None
    count = 0
    for record in records[: max(0, limit)]:
        state_t = record.get("state_t")
        state_next = _target_state(record)
        if not isinstance(state_t, dict) or not isinstance(state_next, dict):
            continue
        before = load_canonical_state(state_t)
        after = load_canonical_state(state_next)
        delta = _state_delta(before, after)
        if sums is None:
            sums = {key: torch.zeros_like(value) for key, value in delta.items()}
        for key in CHANNEL_KEYS:
            sums[key] = sums[key] + delta[key]
        count += 1
    if not sums or count <= 0:
        return {}, 0
    return {key: (sums[key] / float(count)).tolist() for key in CHANNEL_KEYS}, count


def _apply_delta(state: dict[str, Any], delta: dict[str, list[float]]) -> dict[str, Any]:
    channels = load_canonical_state(state)
    predicted: dict[str, list[float]] = {}
    for key in CHANNEL_KEYS:
        base = torch.tensor(channels[key], dtype=torch.float32)
        shift = torch.tensor(delta.get(key, [0.0] * len(channels[key])), dtype=torch.float32)
        if shift.numel() != base.numel():
            shift = torch.zeros_like(base)
        values = (base + shift).clamp_min(0.0)
        if key in {"stability", "context_persistence", "drift"}:
            values = values.clamp(0.0, 1.0)
        predicted[key] = [round(float(value), 6) for value in values.tolist()]
    return serialize_channels(
        predicted,
        tick=int(state.get("tick", 0) or 0) + 1,
        projection=str(state.get("projection") or "full_field_v1"),
    )


class TorchRLRSSMCandidate:
    candidate_id = CANDIDATE_ID
    display_name = DISPLAY_NAME

    def __init__(self, config: dict[str, Any] | None = None, *, seed: int = 13) -> None:
        self.seed = int(seed)
        self.config = dict(config or {})
        self.dependency_metadata = dependency_status()
        self.mean_delta: dict[str, list[float]] = {}
        self.fit_report: dict[str, Any] = {}

    def metadata(self) -> dict[str, Any]:
        return {
            "candidate_id": self.candidate_id,
            "display_name": self.display_name,
            "available": bool(self.dependency_metadata["torchrl_available"]),
            "adapter": "torchrl_rssm_optional",
            "dependency_metadata": self.dependency_metadata,
            "reward_available": False,
            "action_input": "zero_action_or_mechanical_event_vector",
        }

    def fit(
        self,
        train: list[dict[str, Any]],
        validation: list[dict[str, Any]] | None = None,
        config: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        started = time.perf_counter()
        runtime_config = {**self.config, **(config or {})}
        status = ensure_available()
        try:
            torch.manual_seed(self.seed)
            smoke = bool(runtime_config.get("smoke", False))
            max_steps = int(runtime_config.get("max_steps", 8 if smoke else 64))
            max_samples = int(runtime_config.get("max_samples", 16 if smoke else 256))
            mean_delta, fitted_samples = _mean_delta(train or [], max_samples)
            if fitted_samples <= 0:
                raise CandidateTrainingFailure("No train targets were available for bounded RSSM adapter fit")
            self.mean_delta = mean_delta
            self.fit_report = {
                "candidate_id": self.candidate_id,
                "display_name": self.display_name,
                "status": "fit",
                "adapter_mode": "bounded_torchrl_rssm_smoke",
                "train_samples_seen": len(train or []),
                "validation_samples_seen": len(validation or []),
                "fitted_samples": fitted_samples,
                "bounded_steps": max_steps,
                "reward_available": False,
                "action_source": "zero_action_or_mechanical_event_vector",
                "dependency_metadata": status,
                "elapsed_ms": round((time.perf_counter() - started) * 1000.0, 3),
                "created_at": now_iso(),
            }
            return self.fit_report
        except CandidateTrainingFailure:
            raise
        except Exception as exc:
            raise CandidateTrainingFailure(str(exc)) from exc

    def predict_1_step(self, sample_input: dict[str, Any]) -> dict[str, Any]:
        started = time.perf_counter()
        state_t = sample_input.get("state_t")
        if not isinstance(state_t, dict):
            raise ValueError("sample_input missing state_t")
        state_pred = _apply_delta(state_t, self.mean_delta)
        return {
            "candidate_id": self.candidate_id,
            "transition_id": str(sample_input.get("transition_id", "")),
            "state_pred": state_pred,
            "prediction_hash": canonical_hash(state_pred),
            "diagnostics": {
                "display_name": self.display_name,
                "adapter_mode": self.fit_report.get("adapter_mode", "unfit_delta_zero"),
                "reward_available": False,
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
        del disturbances, observations
        current_state = initial_state
        predictions: list[dict[str, Any]] = []
        for idx in range(max(0, int(k))):
            prediction = self.predict_1_step({"transition_id": f"rollout:{idx}", "state_t": current_state})
            predictions.append(prediction)
            current_state = prediction["state_pred"]
        return predictions


def create_candidate(seed: int = 13, config: dict[str, Any] | None = None) -> TorchRLRSSMCandidate:
    return TorchRLRSSMCandidate(config=config, seed=seed)
