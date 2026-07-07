from __future__ import annotations

import argparse
import json
from pathlib import Path

from latent_world_core.probes.real_disturbance import run_probe


REPORT_PATH = Path("verification/real_adapter_report.json")


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--limit", type=int, default=50)
    args = parser.parse_args()
    report = run_probe(args.limit)
    report["adapter_limit"] = args.limit
    report["real_adapter_batch"] = report.get("loaded_real_signals", 0)
    REPORT_PATH.parent.mkdir(parents=True, exist_ok=True)
    REPORT_PATH.write_text(json.dumps(report, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    for key in [
        "model_assets_passed",
        "encoder_contract_passed",
        "projection_to_128_ok",
        "disturbance_dim",
        "field_state_changed",
        "random_vector_used_for_real_input",
        "hash_only_vector_used_for_real_input",
        "task_detected",
        "old_recall_used",
    ]:
        print(f"{key}={str(report.get(key)).lower()}")
    print(f"real_adapter_batch={report.get('real_adapter_batch')}")
    if report.get("status") != "pass":
        raise SystemExit(f"real_adapter_blocked={report.get('blocked_reason')}")


if __name__ == "__main__":
    main()

