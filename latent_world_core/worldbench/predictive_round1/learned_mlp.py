from __future__ import annotations

import importlib.util
import json
from pathlib import Path
from typing import Any, Iterable

from .candidate import (
    BaseCandidate,
    add_vectors,
    feature_vector,
    make_failure_record,
    make_prediction_record,
    manifest_payload,
    mean_vector,
    parameter_hash,
    state_from_sample,
    state_like,
    state_vector,
    sub_vectors,
    target_state_from_sample,
)


TORCH_AVAILABLE = importlib.util.find_spec("torch") is not None
NUMPY_AVAILABLE = importlib.util.find_spec("numpy") is not None


def _rows_to_xy(rows: list[dict[str, Any]], state_dim: int) -> tuple[list[list[float]], list[list[float]]]:
    xs: list[list[float]] = []
    ys: list[list[float]] = []
    for row in rows:
        target = target_state_from_sample(row)
        if target is None:
            continue
        current = state_vector(state_from_sample(row), max_values=state_dim)
        target_vec = state_vector(target, max_values=state_dim)
        delta = sub_vectors(target_vec, current)
        if len(delta) < state_dim:
            delta = delta + [0.0] * (state_dim - len(delta))
        xs.append(feature_vector(row, state_dim=state_dim))
        ys.append(delta[:state_dim])
    return xs, ys


def _mse(pred: list[list[float]], target: list[list[float]]) -> float:
    total = 0.0
    count = 0
    for a, b in zip(pred, target):
        for x, y in zip(a, b):
            total += (x - y) ** 2
            count += 1
    return total / max(count, 1)


class MLPDeltaCandidate(BaseCandidate):
    candidate_id = "mlp_delta"
    candidate_kind = "learned_offline"
    transition_model_family = "mlp_delta_transition"
    learned_dynamics = True

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.state_dim = int(self.config.get("state_dim", 64))
        self.hidden_dim = int(self.config.get("hidden_dim", 64))
        self.epochs = int(self.config.get("epochs", 8))
        self.lr = float(self.config.get("lr", 1e-3))
        self.model: Any = None
        self.mean_delta: list[float] = []
        self.checkpoint_ref = ""
        self.param_hash = "sha256:0"
        self.parameter_count = 0
        self.backend = "torch" if TORCH_AVAILABLE else "numpy" if NUMPY_AVAILABLE else "mean_delta_fallback"

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None, config: dict[str, Any] | None = None) -> dict[str, Any]:
        if config:
            self.config.update(config)
        train_rows = list(train)
        validation_rows = list(validation or [])
        x_train, y_train = _rows_to_xy(train_rows, self.state_dim)
        x_val, y_val = _rows_to_xy(validation_rows, self.state_dim)
        if not x_train:
            self.mean_delta = []
            self._learning_curve = [{"epoch": 0, "status": "failed", "reason": "no_train_targets"}]
            self._manifest = self.metadata(status="failed", extra={"failure": "no train targets"})
            return self._manifest
        if TORCH_AVAILABLE:
            self._fit_torch(x_train, y_train, x_val, y_val)
        elif NUMPY_AVAILABLE:
            self._fit_numpy(x_train, y_train, x_val, y_val)
        else:
            self.mean_delta = mean_vector(y_train)
            self._learning_curve = [{"epoch": 0, "status": "dependency_unavailable", "train_loss": _mse([self.mean_delta] * len(y_train), y_train)}]
        self._manifest = self.metadata()
        return self._manifest

    def _fit_torch(self, x_train: list[list[float]], y_train: list[list[float]], x_val: list[list[float]], y_val: list[list[float]]) -> None:
        import torch

        torch.manual_seed(int(self.config.get("seed", 17)))
        model = torch.nn.Sequential(
            torch.nn.Linear(len(x_train[0]), self.hidden_dim),
            torch.nn.ReLU(),
            torch.nn.Linear(self.hidden_dim, self.state_dim),
        )
        opt = torch.optim.AdamW(model.parameters(), lr=self.lr)
        x = torch.tensor(x_train, dtype=torch.float32)
        y = torch.tensor(y_train, dtype=torch.float32)
        xv = torch.tensor(x_val or x_train[:1], dtype=torch.float32)
        yv = torch.tensor(y_val or y_train[:1], dtype=torch.float32)
        self._learning_curve = []
        for epoch in range(max(1, self.epochs)):
            opt.zero_grad()
            pred = model(x)
            loss = torch.nn.functional.mse_loss(pred, y)
            loss.backward()
            opt.step()
            with torch.no_grad():
                val_loss = torch.nn.functional.mse_loss(model(xv), yv)
            self._learning_curve.append({
                "epoch": epoch + 1,
                "train_loss": round(float(loss.detach().cpu()), 8),
                "validation_error": round(float(val_loss.detach().cpu()), 8),
            })
        self.model = model
        self.parameter_count = sum(param.numel() for param in model.parameters())
        state = {key: value.detach().cpu().round(decimals=6).tolist() for key, value in model.state_dict().items()}
        self.param_hash = parameter_hash(state)
        self._write_checkpoint({"backend": "torch", "state_dict": state})

    def _fit_numpy(self, x_train: list[list[float]], y_train: list[list[float]], x_val: list[list[float]], y_val: list[list[float]]) -> None:
        import numpy as np

        x = np.asarray(x_train, dtype=float)
        y = np.asarray(y_train, dtype=float)
        x_aug = np.concatenate([x, np.ones((x.shape[0], 1))], axis=1)
        weights = np.linalg.pinv(x_aug) @ y
        pred = x_aug @ weights
        val_loss = 0.0
        if x_val and y_val:
            xv = np.concatenate([np.asarray(x_val, dtype=float), np.ones((len(x_val), 1))], axis=1)
            val_loss = float(np.mean((xv @ weights - np.asarray(y_val, dtype=float)) ** 2))
        self.model = weights
        self.parameter_count = int(weights.size)
        self.param_hash = parameter_hash(weights.round(6).tolist())
        self._learning_curve = [{"epoch": 1, "train_loss": round(float(np.mean((pred - y) ** 2)), 8), "validation_error": round(val_loss, 8)}]
        self._write_checkpoint({"backend": "numpy_lstsq", "weights": weights.round(8).tolist()})

    def _write_checkpoint(self, payload: dict[str, Any]) -> None:
        path = self.artifact_dir / "candidate_outputs" / f"{self.candidate_id}_checkpoint.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(payload, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        self.checkpoint_ref = str(path)

    def _predict_delta(self, sample: dict[str, Any]) -> list[float]:
        if self.model is None:
            return self.mean_delta
        x = feature_vector(sample, state_dim=self.state_dim)
        if self.backend == "torch":
            import torch

            with torch.no_grad():
                pred = self.model(torch.tensor([x], dtype=torch.float32))[0]
            return [float(value) for value in pred.detach().cpu().tolist()]
        if self.backend == "numpy":
            import numpy as np

            x_aug = np.asarray(x + [1.0], dtype=float)
            return [float(value) for value in (x_aug @ self.model).tolist()]
        return self.mean_delta

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        current = state_from_sample(sample)
        pred_vec = add_vectors(state_vector(current, max_values=self.state_dim), self._predict_delta(sample))
        return make_prediction_record(
            self.candidate_id,
            sample,
            state_like(current, pred_vec),
            diagnostics={"backend": self.backend, "checkpoint_ref": self.checkpoint_ref},
        )

    def export_checkpoint(self) -> dict[str, Any]:
        return {"candidate_id": self.candidate_id, "checkpoint_ref": self.checkpoint_ref, "checkpoint_hash": self.param_hash}

    def metadata(self, status: str = "available", extra: dict[str, Any] | None = None) -> dict[str, Any]:
        curve_ref = ""
        if self._learning_curve:
            path = self.artifact_dir / "candidate_outputs" / f"{self.candidate_id}_learning_curve.jsonl"
            from .candidate import write_jsonl

            curve_ref = str(write_jsonl(path, self._learning_curve))
        merged = {"display_name": "MLP delta transition", "backend": self.backend, "dependency_failure": None if TORCH_AVAILABLE else "torch unavailable"}
        if extra:
            merged.update(extra)
        return manifest_payload(
            candidate_id=self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            learned_dynamics=True,
            online_update_supported=False,
            parameter_count=self.parameter_count,
            trainable_parameter_hash=self.param_hash,
            checkpoint_ref=self.checkpoint_ref,
            learning_curve_ref=curve_ref,
            optimizer_config={"optimizer": "AdamW" if self.backend == "torch" else self.backend, "lr": self.lr, "epochs": self.epochs},
            status=status,
            extra=merged,
        )


def create_candidate(config: dict[str, Any] | None = None) -> MLPDeltaCandidate:
    return MLPDeltaCandidate(config=config)


def dependency_failure_record() -> dict[str, Any] | None:
    if TORCH_AVAILABLE or NUMPY_AVAILABLE:
        return None
    return make_failure_record("mlp_delta", "dependency_check", "torch and numpy unavailable")
