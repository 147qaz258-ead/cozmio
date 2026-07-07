"""Learning-to-Rank model wrapper for Wake Anchor ranking.

Uses XGBoost with rank:ndcg objective.  If no trained model is available,
the LTRModel returns uniform scores (fallback mode) so the LTRRanker can
degrade gracefully to cross-encoder or keyword-based sorting.

Design constraint (from plan):
    "排序框架可以买，但训练目标必须自研。"
    The ranking framework (XGBoost) can be bought; the training objective
    must be self-developed.
"""
from __future__ import annotations

import numpy as np


class LTRModel:
    """XGBoost-based Learning-to-Rank model with uniform-score fallback."""

    def __init__(self, model_path: str | None = None) -> None:
        self._model = None
        self._trained = False

        if model_path is not None:
            self._load(model_path)

    # ------------------------------------------------------------------
    # Public API
    # ------------------------------------------------------------------

    @property
    def is_trained(self) -> bool:
        return self._trained

    def predict(self, features: np.ndarray) -> np.ndarray:
        """Predict relevance scores for each row of *features*.

        If no trained model is available, returns uniform scores (all 1.0)
        so that downstream ranking can degrade gracefully.
        """
        if not self._trained or self._model is None:
            return np.ones(features.shape[0], dtype=np.float64)

        dmatrix = self._make_dmatrix(features)
        scores = self._model.predict(dmatrix)
        return np.asarray(scores, dtype=np.float64)

    def save(self, path: str) -> None:
        """Save the trained model to disk."""
        if self._model is None:
            raise RuntimeError("No trained model to save")
        self._model.save_model(path)

    # ------------------------------------------------------------------
    # Internal helpers
    # ------------------------------------------------------------------

    def _load(self, path: str) -> None:
        """Load a trained XGBoost model from disk."""
        try:
            import xgboost as xgb

            self._model = xgb.Booster()
            self._model.load_model(path)
            self._trained = True
        except ImportError:
            self._trained = False
        except Exception:
            self._trained = False

    @staticmethod
    def _make_dmatrix(features: np.ndarray) -> "xgb.DMatrix":
        """Build an XGBoost DMatrix from a feature matrix."""
        import xgboost as xgb

        return xgb.DMatrix(features)
