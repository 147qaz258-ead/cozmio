import argparse
import json
import os
import subprocess
import sys
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

def _now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()

def run_phase1(world_dir: Path, data_dir: Path, duration_s: int):
    print(f"[phase1] Starting Phase 1 experiment for {duration_s} seconds...", flush=True)
    
    # Spawn world daemon
    daemon_proc = subprocess.Popen(
        [sys.executable, "-m", "latent_world_core.daemon",
         "--world-dir", str(world_dir),
         "--data-dir", str(data_dir)],
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )

    metrics = []
    snapshot_path = world_dir / "state_snapshot.json"
    signal_queue_path = world_dir / "signal_queue.jsonl"
    
    last_signal_count = 0
    if signal_queue_path.exists():
        with open(signal_queue_path, "r", encoding="utf-8") as f:
            last_signal_count = sum(1 for _ in f)
            
    start_time = time.time()
    next_sample_time = start_time + 60
    
    try:
        while True:
            now = time.time()
            if now >= start_time + duration_s:
                break
                
            if daemon_proc.poll() is not None:
                print(f"[phase1] ERROR: World daemon crashed with code {daemon_proc.returncode}!", flush=True)
                break
                
            if now >= next_sample_time:
                # Sample metrics
                sample = {"timestamp": _now_iso(), "elapsed_s": int(now - start_time)}
                
                if snapshot_path.exists():
                    try:
                        with open(snapshot_path, "r", encoding="utf-8") as f:
                            snap = json.load(f)
                            sample["active_cells"] = snap.get("active_cells", 0)
                            sample["mean_energy"] = snap.get("mean_energy", 0.0)
                            sample["mean_prediction_error"] = snap.get("mean_prediction_error", 0.0)
                            sample["edge_weight_std"] = snap.get("edge_weight_std", 0.0)
                            sample["attractors"] = len(snap.get("attractors", []))
                            sample["attractor_details"] = snap.get("attractors", [])
                    except Exception as e:
                        print(f"[phase1] Warn: could not read snapshot: {e}")
                
                # Count signals
                current_signal_count = last_signal_count
                if signal_queue_path.exists():
                    try:
                        with open(signal_queue_path, "r", encoding="utf-8") as f:
                            current_signal_count = sum(1 for _ in f)
                    except Exception:
                        pass
                        
                signals_this_minute = current_signal_count - last_signal_count
                if signals_this_minute < 0:
                    signals_this_minute = current_signal_count # file truncated
                last_signal_count = current_signal_count
                
                sample["signals_this_minute"] = signals_this_minute
                metrics.append(sample)
                
                print(f"[phase1] Sample {len(metrics)}: {sample['active_cells']} cells, "
                      f"E={sample.get('mean_energy',0):.3f}, "
                      f"signals={signals_this_minute}", flush=True)
                
                next_sample_time += 60
                
            time.sleep(1.0)
    finally:
        if daemon_proc.poll() is None:
            daemon_proc.terminate()
            daemon_proc.wait(timeout=5)
            
    print("[phase1] Experiment finished. Analyzing results...", flush=True)
    
    # Analysis
    report = {
        "schema_version": "phase1_v1",
        "started_at": datetime.fromtimestamp(start_time, timezone.utc).isoformat(),
        "duration_s": duration_s,
        "samples": metrics,
        "criteria": {}
    }
    
    if len(metrics) > 0:
        # 1. Signal density
        avg_signals = sum(m.get("signals_this_minute", 0) for m in metrics) / len(metrics)
        report["criteria"]["signal_density"] = {
            "value": avg_signals,
            "passed": avg_signals > 10,
            "description": "> 10 signals/min"
        }
        
        # 2. Energy non-monotonic decay
        half = len(metrics) // 2
        if half > 0:
            first_half_e = sum(m.get("mean_energy", 0) for m in metrics[:half]) / half
            second_half_e = sum(m.get("mean_energy", 0) for m in metrics[half:]) / half
            report["criteria"]["energy_non_monotonic"] = {
                "first_half_e": first_half_e,
                "second_half_e": second_half_e,
                "passed": second_half_e > first_half_e * 0.5,
                "description": "second_half_e > first_half_e * 0.5"
            }
        
        # 3. Edge weight differentiation
        first_std = metrics[0].get("edge_weight_std", 0)
        last_std = metrics[-1].get("edge_weight_std", 0)
        report["criteria"]["edge_weight_diff"] = {
            "increment": last_std - first_std,
            "passed": (last_std - first_std) > 0.05,
            "description": "increment > 0.05"
        }
        
        # 4. Attractor formation
        has_attractor = any(m.get("attractors", 0) > 0 for m in metrics)
        report["criteria"]["attractor_formation"] = {
            "passed": has_attractor,
            "description": "at least 1 attractor formed"
        }
        
        # 5. Prediction error non-diverging
        if half > 0:
            first_half_pe = sum(m.get("mean_prediction_error", 0) for m in metrics[:half]) / half
            second_half_pe = sum(m.get("mean_prediction_error", 0) for m in metrics[half:]) / half
            report["criteria"]["pe_non_diverging"] = {
                "first_half_pe": first_half_pe,
                "second_half_pe": second_half_pe,
                "passed": second_half_pe <= first_half_pe * 1.5,
                "description": "second_half_pe <= first_half_pe * 1.5"
            }
            
        passes = sum(1 for k, v in report["criteria"].items() if v.get("passed", False))
        report["overall_passed"] = passes >= 3
        report["pass_count"] = passes
    else:
        report["overall_passed"] = False
        report["error"] = "No metrics collected"
        
    out_dir = Path("verification")
    out_dir.mkdir(exist_ok=True)
    out_file = out_dir / "world_phase1_report.json"
    with open(out_file, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2, ensure_ascii=False)
        
    print(f"[phase1] Report saved to {out_file}", flush=True)
    if report["overall_passed"]:
        print("[phase1] SUCCESS: Phase 1 passed >= 3 criteria!", flush=True)
    else:
        print("[phase1] FAILED: Phase 1 did not meet 3 criteria.", flush=True)

if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("--data-dir", required=True)
    parser.add_argument("--duration", default="60m")
    args = parser.parse_args()
    
    data_dir = Path(args.data_dir)
    world_dir = data_dir / "world"
    
    if args.duration.endswith("m"):
        dur_s = int(args.duration[:-1]) * 60
    else:
        dur_s = int(args.duration)
        
    run_phase1(world_dir, data_dir, dur_s)
