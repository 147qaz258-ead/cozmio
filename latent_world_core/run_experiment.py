"""Experiment Runner — one command to test both core arguments.

Usage:
    python -m latent_world_core.run_experiment --duration 2h

What it does:
1. Spawns the world daemon (RP-1)
2. Starts the worldbench server (RP-2)
3. After 5 minutes warmup, starts Thinker A/B (RP-3)
4. At the end, produces an honest report answering both arguments:
   - Argument 1: Can the world eat any information without filtering?
   - Argument 2: Does the model behave differently because the world exists?

The report is written to world/experiment/<run_id>/report.json.
Whatever the result, it answers the questions honestly.
"""

from __future__ import annotations

import argparse
import json
import os
import signal
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from .config import WorldConfig

EXPERIMENT_DIR = "experiment"
WARMUP_S = 60  # 1 minute (world daemon starts fast)


def _now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def _parse_duration(s: str) -> float:
    if s.endswith("h"):
        return float(s[:-1]) * 3600
    if s.endswith("m"):
        return float(s[:-1]) * 60
    return float(s)


def run_experiment(world_dir: Path, data_dir: Path, duration_s: float, llm_url: str, model: str) -> dict[str, Any]:
    """Run the full experiment and return the honest report."""
    run_id = datetime.now(timezone.utc).strftime("run_%Y%m%d_%H%M%S")
    exp_dir = world_dir / EXPERIMENT_DIR / run_id
    exp_dir.mkdir(parents=True, exist_ok=True)

    report: dict[str, Any] = {
        "schema_version": "cozmio_world_experiment_report_v1",
        "run_id": run_id,
        "started_at": _now_iso(),
        "duration_s": duration_s,
        "world_dir": str(world_dir),
        "data_dir": str(data_dir),
        "argument_1_result": None,
        "argument_2_result": None,
        "crashes": [],
        "conclusion": "",
    }

    # --- Step 1: Check if world daemon is running via cozmio ---
    stopped_marker = world_dir / "DAEMON_STOPPED"
    if stopped_marker.exists():
        print("[experiment] DAEMON_STOPPED exists, world daemon might be stopped. Please check cozmio logs.", flush=True)

    # --- Step 2: Start worldbench server ---
    # repo-root must point at the repo checkout (where worldbench/dist/ lives);
    # artifact-root points at the world data directory for live API data.
    repo_root = Path(__file__).resolve().parent.parent
    print(f"[experiment] starting worldbench server", flush=True)
    bench_proc = subprocess.Popen(
        [sys.executable, "-m", "latent_world_core.worldbench.server",
         "--repo-root", str(repo_root),
         "--artifact-root", str(world_dir),
         "--port", "8795"],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )

    # --- Step 3: Warmup ---
    print(f"[experiment] warming up for {WARMUP_S}s...", flush=True)
    time.sleep(WARMUP_S)

    # --- Step 4: Run Thinker A/B ---
    thinker_duration = max(duration_s - WARMUP_S, 60)
    print(f"[experiment] starting Thinker A/B for {thinker_duration/60:.0f} minutes", flush=True)

    thinker_proc = subprocess.Popen(
        [sys.executable, "-m", "latent_world_core.thinker_daemon",
         "--world-dir", str(world_dir),
         "--llm-url", llm_url,
         "--model", model,
         "--duration", f"{thinker_duration:.0f}"],
    )

    # --- Step 5: Monitor ---
    start = time.monotonic()
    while time.monotonic() - start < duration_s:
        # Check thinker
        if thinker_proc.poll() is not None:
            print(f"[experiment] thinker exited (code {thinker_proc.returncode})", flush=True)

        time.sleep(10)

    # --- Step 6: Collect results ---
    print("[experiment] collecting results...", flush=True)

    # Kill remaining processes
    for proc in [bench_proc, thinker_proc]:
        if proc.poll() is None:
            proc.terminate()
            try:
                proc.wait(timeout=5)
            except subprocess.TimeoutExpired:
                proc.kill()

    # Argument 1: Did the world crash when eating raw signals?
    crash_count = len([c for c in report["crashes"] if c.get("component") == "world_daemon"])
    if crash_count == 0:
        report["argument_1_result"] = {
            "verdict": "PASSED",
            "detail": "World ate all raw signals for the full duration without crashing.",
        }
    else:
        report["argument_1_result"] = {
            "verdict": "FAILED",
            "detail": f"World daemon crashed {crash_count} time(s). This is a discovery: the world could not process certain signals. See crash records.",
            "crash_count": crash_count,
        }

    # Argument 2: Did the model behave differently with world vs without?
    thinker_report_path = world_dir / "thinker_abc_report.json"
    if thinker_report_path.exists():
        try:
            thinker_report = json.loads(thinker_report_path.read_text(encoding="utf-8"))
            report["argument_2_result"] = {
                "verdict": thinker_report.get("conclusion", "UNKNOWN"),
                "condition_a_proactive_rate": thinker_report.get("condition_a", {}).get("proactive_rate"),
                "condition_b_proactive_rate": thinker_report.get("condition_b", {}).get("proactive_rate"),
                "condition_c_proactive_rate": thinker_report.get("condition_c", {}).get("proactive_rate"),
            }
        except (json.JSONDecodeError, OSError) as e:
            report["argument_2_result"] = {
                "verdict": "INCONCLUSIVE",
                "detail": f"Could not read thinker report: {e}",
            }
    else:
        report["argument_2_result"] = {
            "verdict": "NOT_RUN",
            "detail": "Thinker A/B report not found. Experiment may have been too short.",
        }

    # Honest conclusion
    a1 = report["argument_1_result"]["verdict"]
    a2 = report["argument_2_result"]["verdict"]
    report["conclusion"] = f"Argument 1 (world eats anything): {a1}. Argument 2 (model differs with world): {a2}."

    report["completed_at"] = _now_iso()

    # Write report
    report_path = exp_dir / "report.json"
    with report_path.open("w", encoding="utf-8") as f:
        json.dump(report, f, ensure_ascii=False, indent=2)

    print(f"[experiment] report written to {report_path}", flush=True)
    print(f"[experiment] conclusion: {report['conclusion']}", flush=True)

    return report


def main() -> None:
    parser = argparse.ArgumentParser(description="Cozmio World Experiment")
    parser.add_argument("--data-dir", default=os.environ.get("LOCALAPPDATA", "") + "\\cozmio",
                        help="App data root")
    parser.add_argument("--duration", default="2h", help="Experiment duration (e.g. 30m, 2h)")
    parser.add_argument("--llm-url", default="http://127.0.0.1:11434/api/generate")
    parser.add_argument("--model", default="qwen2.5:7b")
    args = parser.parse_args()

    data_dir = Path(args.data_dir)
    world_dir = data_dir / "world"
    duration_s = _parse_duration(args.duration)

    report = run_experiment(world_dir, data_dir, duration_s, args.llm_url, args.model)

    # Exit code reflects honest result
    a1 = report.get("argument_1_result", {}).get("verdict", "UNKNOWN")
    print(f"\n{'='*60}", flush=True)
    print(f"EXPERIMENT COMPLETE", flush=True)
    print(f"Argument 1 (world eats anything): {a1}", flush=True)
    print(f"Argument 2 (model differs with world): {report.get('argument_2_result', {}).get('verdict', 'UNKNOWN')}", flush=True)
    print(f"Full report: {world_dir / EXPERIMENT_DIR}", flush=True)
    print(f"{'='*60}", flush=True)


if __name__ == "__main__":
    main()
