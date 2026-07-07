"""Build BM25 index from anchor data.

Usage:
    python -m latent_world_core.scripts.build_anchor_index [--output PATH]

Reads anchor data from the configured source and writes a BM25 index
to the specified output directory.
"""
from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

from latent_world_core.retrieval_bm25 import BM25Retriever
from latent_world_core.wake_anchor import Anchor


def _load_anchors_from_jsonl(path: Path) -> list[Anchor]:
    """Load anchors from a JSONL file (one JSON object per line)."""
    anchors: list[Anchor] = []
    with path.open("r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if not line:
                continue
            data = json.loads(line)
            anchors.append(Anchor.from_dict(data))
    return anchors


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(
        description="Build BM25 index from anchor data"
    )
    parser.add_argument(
        "--input",
        type=Path,
        default=Path("latent_world_core/data/anchors.jsonl"),
        help="Path to JSONL file containing anchor data",
    )
    parser.add_argument(
        "--output",
        type=Path,
        default=Path("latent_world_core/data/bm25_index"),
        help="Directory to write the BM25 index to",
    )
    args = parser.parse_args(argv)

    input_path: Path = args.input
    output_path: Path = args.output

    if not input_path.exists():
        print(f"Input file not found: {input_path}", file=sys.stderr)
        sys.exit(1)

    anchors = _load_anchors_from_jsonl(input_path)
    print(f"Loaded {len(anchors)} anchors from {input_path}")

    retriever = BM25Retriever(index_path=output_path)
    retriever.index(anchors)
    print(f"BM25 index built and saved to {output_path}")


if __name__ == "__main__":
    main()
