from __future__ import annotations

import importlib.util
import math
from typing import Any, Iterable

from .baselines import BaseCandidate, make_failure, make_manifest, make_prediction, state_from_sample, state_like, state_values_dict, write_json
from .input_features import HISTORY_WINDOW


def _flatten_numeric(value: Any, prefix: str = "") -> dict[str, float]:
    result: dict[str, float] = {}
    if isinstance(value, bool):
        result[prefix] = 1.0 if value else 0.0
    elif isinstance(value, (int, float)) and math.isfinite(float(value)):
        result[prefix] = float(value)
    elif isinstance(value, dict):
        for key in sorted(value):
            child = f"{prefix}.{key}" if prefix else str(key)
            result.update(_flatten_numeric(value[key], child))
    elif isinstance(value, list):
        for index, item in enumerate(value):
            child = f"{prefix}[{index}]"
            result.update(_flatten_numeric(item, child))
    return result


class _TorchGRUDelta:
    def __init__(self, input_size: int, hidden_size: int, output_size: int, torch_module: Any) -> None:
        self.torch = torch_module
        nn = torch_module.nn
        self.gru = nn.GRU(input_size=input_size, hidden_size=hidden_size, batch_first=True)
        self.head = nn.Sequential(nn.LayerNorm(hidden_size), nn.Linear(hidden_size, output_size))

    def parameters(self) -> Any:
        return list(self.gru.parameters()) + list(self.head.parameters())

    def train(self) -> None:
        self.gru.train()
        self.head.train()

    def eval(self) -> None:
        self.gru.eval()
        self.head.eval()

    def __call__(self, x: Any) -> Any:
        output, _ = self.gru(x)
        return self.head(output[:, -1, :])


class OfflineSequenceGRUCandidate(BaseCandidate):
    candidate_id = "offline_sequence_gru"
    candidate_kind = "learned_offline"
    transition_model_family = "torch_gru_history_delta_v1"

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.torch_available = importlib.util.find_spec("torch") is not None
        self.status = "available" if self.torch_available else "failed_dependency"
        self._failure: dict[str, Any] | None = None
        self.model: Any = None
        self.torch: Any = None
        self.feature_keys: list[str] = []
        self.target_keys: list[str] = []
        self.feature_mean: list[float] = []
        self.feature_std: list[float] = []
        self.epochs = int(self.config.get("epochs") or 2)
        self.hidden_size = int(self.config.get("hidden_size") or 32)
        self.final_loss: float | None = None
        self.residual_scale = 1.0
        self.calibration_loss: float | None = None
        self.persistence_calibration_loss: float | None = None

    def _state_vector(self, state: dict[str, Any]) -> list[float]:
        values = state_values_dict(state)
        return [float(values.get(key, 0.0)) for key in self.target_keys]

    def _history_rows(self, sample: dict[str, Any]) -> list[dict[str, Any]]:
        rows = sample.get("history_t")
        if not isinstance(rows, list):
            return []
        return [row for row in rows[-HISTORY_WINDOW:] if isinstance(row, dict)]

    def _history_matrix(self, sample: dict[str, Any]) -> list[list[float]]:
        rows = self._history_rows(sample)
        matrix: list[list[float]] = []
        for row in rows:
            flat = _flatten_numeric(row)
            matrix.append([float(flat.get(key, 0.0)) for key in self.feature_keys])
        empty = [0.0 for _ in self.feature_keys]
        while len(matrix) < HISTORY_WINDOW:
            matrix.insert(0, list(empty))
        return matrix[-HISTORY_WINDOW:]

    def _build_keys(self, rows: list[dict[str, Any]]) -> None:
        feature_keys: set[str] = set()
        target_keys: set[str] = set()
        for row in rows:
            for history_row in self._history_rows(row):
                feature_keys.update(_flatten_numeric(history_row))
            current = state_values_dict(state_from_sample(row))
            target = state_values_dict(row.get("target_state") if isinstance(row.get("target_state"), dict) else {})
            target_keys.update(current)
            target_keys.update(target)
        self.feature_keys = sorted(feature_keys)
        self.target_keys = sorted(target_keys)

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None) -> dict[str, Any]:
        del validation
        rows = list(train)
        self.train_rows_seen = len(rows)
        if not self.torch_available:
            self._failure = make_failure(self.candidate_id, "torch is not importable", status="failed_dependency", integrated=False)
            return self.metadata()
        usable = [row for row in rows if isinstance(row.get("target_state"), dict) and self._history_rows(row)]
        if not usable:
            self.status = "failed_training_data"
            self._failure = make_failure(self.candidate_id, "no v4 history rows with target_state were available", status=self.status, integrated=False)
            return self.metadata()

        import torch

        self.torch = torch
        torch.manual_seed(7)
        try:
            torch.set_num_threads(min(max(torch.get_num_threads(), 1), 4))
        except RuntimeError:
            pass
        self._build_keys(usable)
        if not self.feature_keys or not self.target_keys:
            self.status = "failed_training_data"
            self._failure = make_failure(self.candidate_id, "empty feature or target key set", status=self.status, integrated=False)
            return self.metadata()

        split_index = int(len(usable) * 0.8) if len(usable) >= 32 else len(usable)
        split_index = min(max(split_index, 1), len(usable))
        train_rows = usable[:split_index]
        calibration_rows = usable[split_index:] or usable
        x_train_raw = torch.tensor([self._history_matrix(row) for row in train_rows], dtype=torch.float32)
        current_train = torch.tensor([self._state_vector(state_from_sample(row)) for row in train_rows], dtype=torch.float32)
        target_train = torch.tensor([self._state_vector(row["target_state"]) for row in train_rows], dtype=torch.float32)
        y_train = target_train - current_train
        mean = x_train_raw.mean(dim=(0, 1), keepdim=True)
        std = x_train_raw.std(dim=(0, 1), keepdim=True).clamp_min(1e-6)
        x = (x_train_raw - mean) / std
        self.feature_mean = mean.reshape(-1).tolist()
        self.feature_std = std.reshape(-1).tolist()
        self.model = _TorchGRUDelta(len(self.feature_keys), self.hidden_size, len(self.target_keys), torch)
        optimizer = torch.optim.AdamW(self.model.parameters(), lr=float(self.config.get("lr") or 0.003), weight_decay=0.0001)
        loss_fn = torch.nn.MSELoss()
        batch_size = int(self.config.get("batch_size") or 256)
        final_loss = 0.0
        self.model.train()
        for _epoch in range(max(self.epochs, 1)):
            order = torch.randperm(x.shape[0])
            for start in range(0, x.shape[0], batch_size):
                batch = order[start : start + batch_size]
                pred = self.model(x[batch])
                loss = loss_fn(pred, y_train[batch])
                optimizer.zero_grad(set_to_none=True)
                loss.backward()
                torch.nn.utils.clip_grad_norm_(self.model.parameters(), 1.0)
                optimizer.step()
                final_loss = float(loss.detach().cpu().item())
        self.final_loss = final_loss
        x_cal_raw = torch.tensor([self._history_matrix(row) for row in calibration_rows], dtype=torch.float32)
        current_cal = torch.tensor([self._state_vector(state_from_sample(row)) for row in calibration_rows], dtype=torch.float32)
        target_cal = torch.tensor([self._state_vector(row["target_state"]) for row in calibration_rows], dtype=torch.float32)
        x_cal = (x_cal_raw - mean) / std
        self.model.eval()
        with torch.no_grad():
            raw_delta = self.model(x_cal)
        scale_losses: list[tuple[float, float]] = []
        for scale in (0.0, 0.05, 0.1, 0.25, 0.5, 1.0):
            loss = loss_fn(current_cal + raw_delta * scale, target_cal)
            scale_losses.append((float(loss.detach().cpu().item()), scale))
        best_loss, best_scale = min(scale_losses, key=lambda item: item[0])
        self.calibration_loss = best_loss
        self.persistence_calibration_loss = next(loss for loss, scale in scale_losses if scale == 0.0)
        self.residual_scale = best_scale
        self.status = "available"
        write_json(
            self.artifact_dir / "candidate_logs" / f"{self.candidate_id}_training.json",
            {
                "schema_version": "cozmio_round2_offline_sequence_gru_training_v1",
                "candidate_id": self.candidate_id,
                "train_rows_seen": self.train_rows_seen,
                "usable_train_rows": len(usable),
                "fit_rows": len(train_rows),
                "calibration_rows": len(calibration_rows),
                "history_window": HISTORY_WINDOW,
                "feature_width": len(self.feature_keys),
                "target_width": len(self.target_keys),
                "epochs": self.epochs,
                "final_loss": self.final_loss,
                "residual_scale": self.residual_scale,
                "calibration_loss": self.calibration_loss,
                "persistence_calibration_loss": self.persistence_calibration_loss,
            },
        )
        return self.metadata()

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        if self.model is None or self.torch is None:
            raise RuntimeError("offline_sequence_gru is not trained")
        x = self.torch.tensor([self._history_matrix(sample)], dtype=self.torch.float32)
        mean = self.torch.tensor(self.feature_mean, dtype=self.torch.float32).reshape(1, 1, -1)
        std = self.torch.tensor(self.feature_std, dtype=self.torch.float32).reshape(1, 1, -1).clamp_min(1e-6)
        x = (x - mean) / std
        self.model.eval()
        with self.torch.no_grad():
            delta = self.model(x).reshape(-1).cpu().tolist()
        current = self._state_vector(state_from_sample(sample))
        predicted_values = [current[index] + float(delta[index]) * self.residual_scale for index in range(len(self.target_keys))]
        predicted_state = state_like(state_from_sample(sample), predicted_values)
        return make_prediction(
            self.candidate_id,
            sample,
            predicted_state,
            diagnostics={
                "method": "torch_gru_history_delta_v1",
                "history_window": HISTORY_WINDOW,
                "feature_width": len(self.feature_keys),
                "target_width": len(self.target_keys),
                "residual_scale": self.residual_scale,
            },
        )

    def failure(self) -> dict[str, Any] | None:
        return self._failure

    def metadata(self) -> dict[str, Any]:
        return make_manifest(
            self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            status=self.status,
            integrated=self.status == "available" and self.torch_available,
            extra={
                "torch_available": self.torch_available,
                "train_rows_seen": self.train_rows_seen,
                "history_window": HISTORY_WINDOW,
                "feature_width": len(self.feature_keys),
                "target_width": len(self.target_keys),
                "epochs": self.epochs,
                "hidden_size": self.hidden_size,
                "final_loss": self.final_loss,
                "residual_scale": self.residual_scale,
                "calibration_loss": self.calibration_loss,
                "persistence_calibration_loss": self.persistence_calibration_loss,
            },
        )
