"""Prepare LTR feature vectors from arena samples.

Reads arena samples from a JSONL file, builds the feature vector for each
sample, and outputs features as a CSV or npz file for training.

Arena JSONL format (one sample per line):
    {
        "event": { <Evidence fields> },
        "candidates": [ { <Anchor fields> }, ... ],
        "retrieval_scores": { "bm25": { "<anchor_id>": score, ... }, "dense": { ... } },
        "cross_encoder_scores": { "<anchor_id>": score, ... },
        "label": <int, relevance grade>
    }
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

import numpy as np

from latent_world_core.ranker_ltr import FEATURE_NAMES, build_feature_vector
from latent_world_core.wake_anchor import Anchor
from latent_world_core.wake_evidence import Evidence


def load_samples(path: str | Path) -> list[dict]:
    """Load arena samples from a JSONL file."""
    samples: list[dict] = []
    with open(path, "r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            samples.append(json.loads(line))
    return samples


def build_features_from_sample(sample: dict) -> tuple[np.ndarray, int, str]:
    """Build feature matrix and label from a single arena sample.

    Returns:
        (features, label, group_id) where features is a 2-D array with one
        row per candidate, label is the relevance grade, and group_id is
        the sample event id for group-based training.
    """
    event = Evidence.from_dict(sample["event"])
    candidates = [Anchor.from_dict(c) for c in sample.get("candidates", [])]
    retrieval_scores = sample.get("retrieval_scores", {})
    ce_scores = sample.get("cross_encoder_scores", {})

    feature_rows = []
    for anchor in candidates:
        ce_score = ce_scores.get(anchor.id, 0.0)
        vec = build_feature_vector(anchor, retrieval_scores, ce_score)
        feature_rows.append(vec)

    if not feature_rows:
        return np.empty((0, len(FEATURE_NAMES)), dtype=np.float64), 0, event.id

    features = np.vstack(feature_rows)
    label = sample.get("label", 0)
    group_id = event.id

    return features, label, group_id


def prepare_features(
    input_path: str | Path,
    output_path: str | Path,
    format: str = "npz",
) -> None:
    """Read arena samples, build feature vectors, and save to disk.

    Args:
        input_path: Path to JSONL arena samples.
        output_path: Path to output file (CSV or npz).
        format: Output format — "csv" or "npz".
    """
    samples = load_samples(input_path)

    all_features: list[np.ndarray] = []
    all_labels: list[int] = []
    all_groups: list[str] = []
    group_sizes: list[int] = []

    for sample in samples:
        features, label, group_id = build_features_from_sample(sample)
        if features.shape[0] == 0:
            continue
        all_features.append(features)
        # Each candidate gets the same label (group-level label)
        all_labels.extend([label] * features.shape[0])
        all_groups.extend([group_id] * features.shape[0])
        group_sizes.append(features.shape[0])

    if not all_features:
        print("No features extracted from input samples.", file=sys.stderr)
        return

    feature_matrix = np.vstack(all_features)
    labels = np.array(all_labels, dtype=np.int32)
    groups = np.array(group_sizes, dtype=np.int32)

    output_path = Path(output_path)
    output_path.parent.mkdir(parents=True, exist_ok=True)

    if format == "csv":
        # CSV: header + data rows
        header = FEATURE_NAMES + ["label", "group_id"]
        with open(output_path, "w", encoding="utf-8") as f:
            f.write(",".join(header) + "\n")
            for i in range(feature_matrix.shape[0]):
                row_vals = [str(v) for v in feature_matrix[i]] + [str(labels[i]), all_groups[i]]
                f.write(",".join(row_vals) + "\n")
    else:
        np.savez(
            str(output_path),
            features=feature_matrix,
            labels=labels,
            groups=groups,
            feature_names=np.array(FEATURE_NAMES),
        )

    print(f"Prepared {feature_matrix.shape[0]} feature vectors "
          f"({len(group_sizes)} groups) -> {output_path}")


def main() -> None:
    parser = argparse.ArgumentParser(description="Prepare LTR features from arena samples")
    parser.add_argument("--input", required=True, help="Path to arena JSONL file")
    parser.add_argument("--output", required=True, help="Output path (CSV or npz)")
    parser.add_argument("--format", choices=["csv", "npz"], default="npz",
                        help="Output format (default: npz)")
    args = parser.parse_args()
    prepare_features(args.input, args.output, format=args.format)


if __name__ == "__main__":
    main()
