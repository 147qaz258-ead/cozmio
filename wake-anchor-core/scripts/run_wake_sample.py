from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
if str(ROOT) not in sys.path:
    sys.path.insert(0, str(ROOT))

from wake_core.arena import load_arena, run_arena
from wake_core.ranker import WakeRanker
from wake_core.retrieval import AnchorRetriever
from wake_core.wake_core import WakeCore


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--samples", default="data/wake_arena_samples.jsonl")
    parser.add_argument("--sample-id", required=True)
    args = parser.parse_args()

    samples = [sample for sample in load_arena(args.samples) if sample.sample_id == args.sample_id]
    if not samples:
        raise SystemExit(f"sample not found: {args.sample_id}")
    core = WakeCore(AnchorRetriever(), WakeRanker())
    result = run_arena(core, samples)[0]
    print(json.dumps(result.decision.to_dict(), ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
