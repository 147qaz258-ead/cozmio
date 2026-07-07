from __future__ import annotations

import importlib.util
import json
from typing import Any, Iterable

from .candidate import (
    BaseCandidate,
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
    write_jsonl,
)
from .learned_mlp import MLPDeltaCandidate


TORCH_AVAILABLE = importlib.util.find_spec("torch") is not None


def _rows_to_sequence(rows: list[dict[str, Any]], state_dim: int) -> tuple[list[list[float]], list[list[float]]]:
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


class GRUMLPCandidate(BaseCandidate):
    candidate_id = "gru_mlp"
    candidate_kind = "learned_offline"
    transition_model_family = "gru_mlp_transition"
    learned_dynamics = True

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.state_dim = int(self.config.get("state_dim", 64))
        self.hidden_dim = int(self.config.get("hidden_dim", 64))
        self.epochs = int(self.config.get("epochs", 6))
        self.lr = float(self.config.get("lr", 1e-3))
        self.model: Any = None
        self.hidden: Any = None
        self.fallback: MLPDeltaCandidate | None = None
        self.parameter_count = 0
        self.param_hash = "sha256:0"
        self.checkpoint_ref = ""
        self.backend = "torch" if TORCH_AVAILABLE else "mlp_delta_fallback"

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None, config: dict[str, Any] | None = None) -> dict[str, Any]:
        if config:
            self.config.update(config)
        train_rows = list(train)
        validation_rows = list(validation or [])
        if not TORCH_AVAILABLE:
            self.fallback = MLPDeltaCandidate({**self.config, "artifact_dir": str(self.artifact_dir)})
            manifest = self.fallback.fit_offline(train_rows, validation_rows, config)
            self._learning_curve = self.fallback.learning_curve()
            self.param_hash = manifest.get("trainable_parameter_hash", "sha256:0")
            self.checkpoint_ref = manifest.get("checkpoint_ref", "")
            self.parameter_count = int(manifest.get("parameter_count", 0))
            self._manifest = self.metadata(status="dependency_fallback", extra={"failure_record": make_failure_record(self.candidate_id, "dependency_check", "torch unavailable")})
            return self._manifest
        x_train, y_train = _rows_to_sequence(train_rows, self.state_dim)
        x_val, y_val = _rows_to_sequence(validation_rows, self.state_dim)
        if not x_train:
            self._learning_curve = [{"epoch": 0, "status": "failed", "reason": "no_train_targets"}]
            self._manifest = self.metadata(status="failed", extra={"failure": "no train targets"})
            return self._manifest
        self._fit_torch(x_train, y_train, x_val, y_val)
        self._manifest = self.metadata()
        return self._manifest

    def _fit_torch(self, x_train: list[list[float]], y_train: list[list[float]], x_val: list[list[float]], y_val: list[list[float]]) -> None:
        import torch

        torch.manual_seed(int(self.config.get("seed", 23)))

        class _Model(torch.nn.Module):
            def __init__(self, input_dim: int, hidden_dim: int, output_dim: int) -> None:
                super().__init__()
                self.gru = torch.nn.GRU(input_dim, hidden_dim, batch_first=True)
                self.head = torch.nn.Sequential(torch.nn.ReLU(), torch.nn.Linear(hidden_dim, output_dim))

            def forward(self, x: Any, hidden: Any = None) -> tuple[Any, Any]:
                out, hidden_next = self.gru(x, hidden)
                return self.head(out), hidden_next

        model = _Model(len(x_train[0]), self.hidden_dim, self.state_dim)
        opt = torch.optim.AdamW(model.parameters(), lr=self.lr)
        x = torch.tensor([x_train], dtype=torch.float32)
        y = torch.tensor([y_train], dtype=torch.float32)
        xv = torch.tensor([x_val or x_train[:1]], dtype=torch.float32)
        yv = torch.tensor([y_val or y_train[:1]], dtype=torch.float32)
        self._learning_curve = []
        for epoch in range(max(1, self.epochs)):
            opt.zero_grad()
            pred, hidden = model(x)
            loss = torch.nn.functional.mse_loss(pred, y)
            loss.backward()
            opt.step()
            with torch.no_grad():
                val_pred, _ = model(xv)
                val_loss = torch.nn.functional.mse_loss(val_pred, yv)
            self.hidden = hidden.detach()
            self._learning_curve.append({
                "epoch": epoch + 1,
                "train_loss": round(float(loss.detach().cpu()), 8),
                "validation_error": round(float(val_loss.detach().cpu()), 8),
                "recurrent_state_hash": self.recurrent_state_hash(),
            })
        self.model = model
        self.parameter_count = sum(param.numel() for param in model.parameters())
        state = {key: value.detach().cpu().round(decimals=6).tolist() for key, value in model.state_dict().items()}
        self.param_hash = parameter_hash(state)
        self._write_checkpoint({"backend": "torch", "state_dict": state})

    def _write_checkpoint(self, payload: dict[str, Any]) -> None:
        path = self.artifact_dir / "candidate_outputs" / f"{self.candidate_id}_checkpoint.json"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps(payload, indent=2, sort_keys=True) + "\n", encoding="utf-8")
        self.checkpoint_ref = str(path)

    def _predict_delta(self, sample: dict[str, Any]) -> list[float]:
        if self.fallback is not None:
            return self.fallback._predict_delta(sample)
        if self.model is None:
            return [0.0] * self.state_dim
        import torch

        x = torch.tensor([[feature_vector(sample, state_dim=self.state_dim)]], dtype=torch.float32)
        with torch.no_grad():
            pred, self.hidden = self.model(x, self.hidden)
        return [float(value) for value in pred[0, -1].detach().cpu().tolist()]

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        current = state_from_sample(sample)
        pred_vec = add_vectors(state_vector(current, max_values=self.state_dim), self._predict_delta(sample))
        return make_prediction_record(
            self.candidate_id,
            sample,
            state_like(current, pred_vec),
            diagnostics={"backend": self.backend, "checkpoint_ref": self.checkpoint_ref, "recurrent_state_hash": self.recurrent_state_hash()},
        )

    def recurrent_state_hash(self) -> str:
        if self.hidden is None:
            return parameter_hash({"candidate_id": self.candidate_id, "hidden": None})
        try:
            return parameter_hash(self.hidden.detach().cpu().round(decimals=6).tolist())
        except AttributeError:
            return parameter_hash(self.hidden)

    def export_checkpoint(self) -> dict[str, Any]:
        return {"candidate_id": self.candidate_id, "checkpoint_ref": self.checkpoint_ref, "checkpoint_hash": self.param_hash}

    def metadata(self, status: str = "available", extra: dict[str, Any] | None = None) -> dict[str, Any]:
        curve_ref = ""
        if self._learning_curve:
            curve_ref = str(write_jsonl(self.artifact_dir / "candidate_outputs" / f"{self.candidate_id}_learning_curve.jsonl", self._learning_curve))
        merged = {"display_name": "GRU / MLP transition", "backend": self.backend}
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


def create_candidate(config: dict[str, Any] | None = None) -> GRUMLPCandidate:
    return GRUMLPCandidate(config=config)
