from __future__ import annotations

import importlib.util
import json
from typing import Any, Iterable

from .candidate import (
    add_vectors,
    feature_vector,
    make_failure_record,
    make_prediction_record,
    manifest_payload,
    parameter_hash,
    state_from_sample,
    state_like,
    state_vector,
    sub_vectors,
    target_state_from_sample,
    transition_id,
    write_jsonl,
)
from .learned_gru import GRUMLPCandidate


TORCH_AVAILABLE = importlib.util.find_spec("torch") is not None


class OnlineGRUCandidate(GRUMLPCandidate):
    candidate_id = "online_gru"
    candidate_kind = "learned_online"
    transition_model_family = "online_gru_transition"
    online_update_supported = True

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.pending_predictions: dict[str, dict[str, Any]] = {}
        self.samples_seen = 0
        self.last_prediction: dict[str, Any] | None = None
        self._optimizer: Any = None
        self._online_model_ready = False

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None, config: dict[str, Any] | None = None) -> dict[str, Any]:
        manifest = super().fit_offline(train, validation, config)
        self._prepare_optimizer()
        self._manifest = self.metadata(status=str(manifest.get("status", "available")))
        return self._manifest

    def _prepare_optimizer(self) -> None:
        if TORCH_AVAILABLE and self.model is not None:
            import torch

            self._optimizer = torch.optim.AdamW(self.model.parameters(), lr=float(self.config.get("online_lr", self.lr)))
            self._online_model_ready = True

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        prediction = super().predict_before_update(sample)
        prediction["diagnostics"]["prequential_order"] = "prediction_before_observe"
        self.pending_predictions[transition_id(sample)] = {
            "prediction_hash": prediction["prediction_hash"],
            "sample": sample,
        }
        self.last_prediction = prediction
        return prediction

    def observe_after_prediction(self, transition_id_value: str, observed_target: dict[str, Any]) -> dict[str, Any]:
        pending = self.pending_predictions.get(str(transition_id_value))
        return {
            "candidate_id": self.candidate_id,
            "transition_id": str(transition_id_value),
            "prediction_existed_before_observe": pending is not None,
            "observed_target_hash": parameter_hash(observed_target),
        }

    def update_online(self, observed_transition: dict[str, Any]) -> dict[str, Any]:
        tid = transition_id(observed_transition)
        pending = self.pending_predictions.pop(tid, None)
        target = target_state_from_sample(observed_transition)
        if pending is None or target is None:
            row = {
                "update_step": len(self._learning_curve) + 1,
                "samples_seen": self.samples_seen,
                "status": "skipped",
                "transition_id": tid,
                "reason": "missing_pending_prediction_or_target",
            }
            self._learning_curve.append(row)
            return row
        self.samples_seen += 1
        loss = self._online_torch_update(pending["sample"], target) if self._online_model_ready else self._fallback_update(pending["sample"], target)
        row = {
            "update_step": len(self._learning_curve) + 1,
            "samples_seen": self.samples_seen,
            "transition_id": tid,
            "train_loss": round(float(loss), 8),
            "validation_error": None,
            "persistence_adjusted_validation_error": None,
            "changed_transition_error": None,
            "checkpoint_hash": self.recurrent_state_hash(),
            "prequential_order_verified": True,
        }
        self._learning_curve.append(row)
        return row

    def _online_torch_update(self, sample: dict[str, Any], target: Any) -> float:
        import torch

        assert self.model is not None
        assert self._optimizer is not None
        current = state_vector(state_from_sample(sample), max_values=self.state_dim)
        target_vec = state_vector(target, max_values=self.state_dim)
        delta = sub_vectors(target_vec, current)
        if len(delta) < self.state_dim:
            delta = delta + [0.0] * (self.state_dim - len(delta))
        x = torch.tensor([[feature_vector(sample, state_dim=self.state_dim)]], dtype=torch.float32)
        y = torch.tensor([[delta[: self.state_dim]]], dtype=torch.float32)
        self._optimizer.zero_grad()
        pred, self.hidden = self.model(x, None)
        loss = torch.nn.functional.mse_loss(pred, y)
        loss.backward()
        self._optimizer.step()
        return float(loss.detach().cpu())

    def _fallback_update(self, sample: dict[str, Any], target: Any) -> float:
        current = state_vector(state_from_sample(sample), max_values=self.state_dim)
        target_vec = state_vector(target, max_values=self.state_dim)
        delta = sub_vectors(target_vec, current)
        pred = self._predict_delta(sample)
        length = min(len(delta), len(pred))
        if length <= 0:
            return 0.0
        return sum((pred[index] - delta[index]) ** 2 for index in range(length)) / length

    def export_checkpoint(self) -> dict[str, Any]:
        if self.model is not None and TORCH_AVAILABLE:
            state = {key: value.detach().cpu().round(decimals=6).tolist() for key, value in self.model.state_dict().items()}
            self.param_hash = parameter_hash(state)
            path = self.artifact_dir / "candidate_outputs" / f"{self.candidate_id}_online_checkpoint.json"
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(json.dumps({"backend": self.backend, "state_dict": state}, indent=2, sort_keys=True) + "\n", encoding="utf-8")
            self.checkpoint_ref = str(path)
        return {"candidate_id": self.candidate_id, "checkpoint_ref": self.checkpoint_ref, "checkpoint_hash": self.param_hash}

    def predict_1_step(self, sample_input: dict[str, Any]) -> dict[str, Any]:
        return self.predict_before_update(sample_input)

    def predict_without_tracking(self, sample: dict[str, Any]) -> dict[str, Any]:
        current = state_from_sample(sample)
        pred_vec = add_vectors(state_vector(current, max_values=self.state_dim), self._predict_delta(sample))
        return make_prediction_record(self.candidate_id, sample, state_like(current, pred_vec), diagnostics={"tracked": False})

    def metadata(self, status: str = "available", extra: dict[str, Any] | None = None) -> dict[str, Any]:
        curve_ref = ""
        if self._learning_curve:
            curve_ref = str(write_jsonl(self.artifact_dir / "candidate_outputs" / f"{self.candidate_id}_learning_curve.jsonl", self._learning_curve))
        failure = None if TORCH_AVAILABLE else make_failure_record(self.candidate_id, "dependency_check", "torch unavailable; online update degraded")
        merged = {
            "display_name": "Online GRU prequential transition",
            "backend": self.backend,
            "prequential_contract": "predict_before_update_then_observe_then_update",
            "dependency_failure": failure,
        }
        if extra:
            merged.update(extra)
        return manifest_payload(
            candidate_id=self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            learned_dynamics=True,
            online_update_supported=True,
            parameter_count=self.parameter_count,
            trainable_parameter_hash=self.param_hash,
            checkpoint_ref=self.checkpoint_ref,
            learning_curve_ref=curve_ref,
            optimizer_config={"offline_lr": self.lr, "online_lr": float(self.config.get("online_lr", self.lr)), "epochs": self.epochs},
            status=status,
            extra=merged,
        )


def create_candidate(config: dict[str, Any] | None = None) -> OnlineGRUCandidate:
    return OnlineGRUCandidate(config=config)
