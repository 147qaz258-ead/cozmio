"""Pairwise Preference Ranker model wrapper.

2-layer MLP that predicts P(anchor_i > anchor_j | features).
When untrained, predict_pair returns 0.5 (no preference).
"""
from __future__ import annotations

import json
from pathlib import Path

import numpy as np


class PairwiseRankerModel:
    """MLP-based pairwise preference model.

    Architecture: Linear(input_dim, hidden_dim) -> ReLU -> Linear(hidden_dim, 1)
    Output is passed through sigmoid to produce a probability in [0, 1].
    """

    def __init__(self, input_dim: int = 8, hidden_dim: int = 32) -> None:
        self._input_dim = input_dim
        self._hidden_dim = hidden_dim
        self._trained = False

        # Initialize weights (Xavier-like) and biases
        scale_in = np.sqrt(2.0 / input_dim)
        scale_hidden = np.sqrt(2.0 / hidden_dim)
        self._w1 = np.random.randn(input_dim, hidden_dim).astype(np.float64) * scale_in
        self._b1 = np.zeros(hidden_dim, dtype=np.float64)
        self._w2 = np.random.randn(hidden_dim, 1).astype(np.float64) * scale_hidden
        self._b2 = np.zeros(1, dtype=np.float64)

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    @property
    def is_trained(self) -> bool:
        return self._trained

    @property
    def input_dim(self) -> int:
        return self._input_dim

    def predict_pair(
        self, feature_i: np.ndarray, feature_j: np.ndarray
    ) -> float:
        """Return probability that anchor i is preferred over anchor j.

        Args:
            feature_i: 1-D feature vector for anchor i.
            feature_j: 1-D feature vector for anchor j.

        Returns:
            Probability in (0, 1).  Untrained model returns 0.5.
        """
        if not self._trained:
            return 0.5

        diff = feature_i - feature_j
        hidden = diff @ self._w1 + self._b1
        hidden = np.maximum(hidden, 0.0)  # ReLU
        logit = float((hidden @ self._w2 + self._b2)[0])
        return _sigmoid(logit)

    def save(self, path: str) -> None:
        """Save model parameters and metadata to disk as JSON + numpy .npz."""
        if not self._trained:
            raise RuntimeError("No trained model to save")
        p = Path(path)
        p.mkdir(parents=True, exist_ok=True)
        np.savez(
            p / "weights.npz",
            w1=self._w1,
            b1=self._b1,
            w2=self._w2,
            b2=self._b2,
        )
        meta = {
            "input_dim": self._input_dim,
            "hidden_dim": self._hidden_dim,
            "trained": self._trained,
        }
        with open(p / "meta.json", "w", encoding="utf-8") as f:
            json.dump(meta, f)

    def load(self, path: str) -> None:
        """Load model parameters and metadata from disk."""
        p = Path(path)
        meta_path = p / "meta.json"
        weights_path = p / "weights.npz"

        if not meta_path.exists() or not weights_path.exists():
            self._trained = False
            return

        with open(meta_path, encoding="utf-8") as f:
            meta = json.load(f)

        self._input_dim = meta["input_dim"]
        self._hidden_dim = meta["hidden_dim"]

        data = np.load(weights_path)
        self._w1 = data["w1"]
        self._b1 = data["b1"]
        self._w2 = data["w2"]
        self._b2 = data["b2"]
        self._trained = meta.get("trained", True)


def _sigmoid(x: float) -> float:
    """Numerically stable sigmoid."""
    if x >= 0:
        return 1.0 / (1.0 + np.exp(-x))
    exp_x = np.exp(x)
    return exp_x / (1.0 + exp_x)
