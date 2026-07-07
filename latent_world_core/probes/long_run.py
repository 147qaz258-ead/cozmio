from __future__ import annotations

import argparse
import json
from pathlib import Path

from latent_world_core.replay import run_replay_sequence


REPORT_PATH = Path("verification/long_run_report.json")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--ticks", type=int, default=3000)
    args = parser.parse_args()
    report = run_replay_sequence(ticks=args.ticks).to_report()
    REPORT_PATH.parent.mkdir(parents=True, exist_ok=True)
    REPORT_PATH.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    for key in ["run_ticks", "energy_not_exploded", "noise_decayed", "stable_context_retained", "repeated_path_deepened", "novel_event_error_spike"]:
        print(f"{key}={str(report[key]).lower()}")
    required = ["energy_not_exploded", "noise_decayed", "stable_context_retained", "repeated_path_deepened", "novel_event_error_spike"]
    failed = [key for key in required if not report.get(key)]
    if report.get("run_ticks", 0) < 3000:
        failed.append("run_ticks")
    if failed:
        raise SystemExit(f"long_run_failed={','.join(failed)}")


if __name__ == "__main__":
    main()

