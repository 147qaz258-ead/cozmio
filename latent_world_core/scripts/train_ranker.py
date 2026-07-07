"""Train an XGBoost rank:ndcg model on prepared LTR features.

Reads prepared features (npz format from prepare_ltr_features.py),
trains an XGBoost model with the rank:ndcg objective, and saves the
trained model to disk.

Design constraint (from plan):
    "排序框架可以买，但训练目标必须自研。"
    XGBoost provides the framework; the training objective (NDCG with
    custom relevance grades derived from arena outcomes) is self-developed.
"""
from __future__ import annotations

import argparse
import sys
from pathlib import Path

import numpy as np


def train_ranker(
    features_path: str | Path,
    model_output_path: str | Path,
    params: dict | None = None,
) -> None:
    """Train an XGBoost rank:ndcg model.

    Args:
        features_path: Path to npz file produced by prepare_ltr_features.py.
        model_output_path: Path to save the trained model.
        params: Optional XGBoost parameter overrides.
    """
    try:
        import xgboost as xgb
    except ImportError:
        print("xgboost is required for training. Install with: pip install xgboost",
              file=sys.stderr)
        sys.exit(1)

    data = np.load(str(features_path), allow_pickle=True)
    features = data["features"]
    labels = data["labels"]
    groups = data["groups"]

    dtrain = xgb.DMatrix(features, label=labels)
    dtrain.set_group(groups)

    default_params = {
        "objective": "rank:ndcg",
        "eval_metric": "ndcg",
        "eta": 0.1,
        "max_depth": 6,
        "min_child_weight": 1,
        "subsample": 0.8,
        "colsample_bytree": 0.8,
        "seed": 42,
    }

    if params:
        default_params.update(params)

    model_output_path = Path(model_output_path)
    model_output_path.parent.mkdir(parents=True, exist_ok=True)

    model = xgb.train(
        default_params,
        dtrain,
        num_boost_round=100,
        evals=[(dtrain, "train")],
        verbose_eval=10,
    )

    model.save_model(str(model_output_path))
    print(f"Model trained and saved to {model_output_path}")


def main() -> None:
    parser = argparse.ArgumentParser(description="Train XGBoost rank:ndcg model")
    parser.add_argument("--features", required=True,
                        help="Path to npz features file")
    parser.add_argument("--output", required=True,
                        help="Output path for trained model")
    parser.add_argument("--params", default=None,
                        help="JSON string of XGBoost parameter overrides")
    args = parser.parse_args()

    params = None
    if args.params:
        import json
        params = json.loads(args.params)

    train_ranker(args.features, args.output, params=params)


if __name__ == "__main__":
    main()
