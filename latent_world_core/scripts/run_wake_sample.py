from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from latent_world_core.arena import load_arena, run_arena  # noqa: E402
from latent_world_core.wake_core import WakeCore  # noqa: E402


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--samples", default="data/wake_arena_samples.jsonl")
    parser.add_argument("--sample-id", default=None)
    args = parser.parse_args()
    samples = load_arena(args.samples)
    if args.sample_id:
        samples = [sample for sample in samples if sample.sample_id == args.sample_id]
    if not samples:
        raise SystemExit("sample not found")
    result = run_arena(WakeCore(), [samples[0]])[0]
    print(json.dumps(result.__dict__, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
