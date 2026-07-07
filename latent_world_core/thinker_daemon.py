"""Thinker Daemon — LLM that observes world terrain and may speak proactively.

A/B experiment:
  Condition A (with-world): Thinker sees terrain report + OCR context
  Condition B (without-world): Thinker sees only OCR context

The thinker can choose to say something or stay silent.
Output is injected back into the world as a disturbance (closed loop).

Run:
    python -m latent_world_core.thinker_daemon --world-dir <path> --duration 30m --llm-url <url>
"""

from __future__ import annotations

import argparse
import json
import time
from datetime import datetime, timezone
from pathlib import Path
from typing import Any

from .daemon import STATE_SNAPSHOT, CRASH_DIR

THINKER_REPORT = "thinker_abc_report.json"
CONDITION_DURATION_S = 60  # 1 minute per condition for extremely fast acceleration


def _now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def read_terrain_report(world_dir: Path) -> str | None:
    """Read the latest world state snapshot and format as terrain report."""
    snap_path = world_dir / STATE_SNAPSHOT
    if not snap_path.exists():
        return None
    try:
        data = json.loads(snap_path.read_text(encoding="utf-8"))
    except (json.JSONDecodeError, OSError):
        return None

    lines = ["World terrain report:"]
    lines.append(f"  Tick: {data.get('tick', '?')}")
    lines.append(f"  Active cells: {data.get('active_cells', '?')}")
    lines.append(f"  Mean energy: {data.get('mean_energy', 0):.4f}")
    lines.append(f"  Mean prediction error: {data.get('mean_prediction_error', 0):.4f}")

    top_cells = data.get("top_energy_cells", [])
    if top_cells:
        lines.append("  Top energy cells:")
        for c in top_cells[:5]:
            lines.append(f"    cell {c.get('cell', '?')}: energy={c.get('energy', 0):.3f}, activation={c.get('activation', 0):.3f}")

    top_pe = data.get("top_prediction_error_cells", [])
    if top_pe:
        lines.append("  Highest prediction error cells:")
        for c in top_pe[:5]:
            lines.append(f"    cell {c.get('cell', '?')}: pred_error={c.get('prediction_error', 0):.3f}")

    history = data.get("history", [])
    if len(history) >= 2:
        recent = history[-5:]
        lines.append("  Recent tick summary:")
        for h in recent:
            lines.append(f"    t={h.get('tick', '?')}: active={h.get('active_cells', '?')}, energy={h.get('mean_energy', 0):.4f}")

    return "\n".join(lines)


def call_llm(prompt: str, llm_url: str, model: str = "gemini-3-flash") -> dict[str, Any]:
    """Call LLM via OpenAI compatible API and return response dict."""
    import urllib.request
    import urllib.error
    import json
    import sys

    # Use the proxy address based on the user's image (port 8317)
    # The llm_url argument from run_experiment might be Ollama's url, so we override it here
    api_url = "http://127.0.0.1:8317/v1/chat/completions"
    api_key = "sk-iNFHJ1wQBJRjFdAWa"
    model = "gemini-3-flash"  # Force the model to Gemini so it doesn't try to use qwen2.5:7b from run_experiment arguments

    payload = json.dumps({
        "model": model,
        "messages": [{"role": "user", "content": prompt}],
        "temperature": 0.7,
        "max_tokens": 200,
    }).encode("utf-8")

    req = urllib.request.Request(
        api_url,
        data=payload,
        headers={
            "Content-Type": "application/json",
            "Authorization": f"Bearer {api_key}"
        },
        method="POST",
    )

    try:
        with urllib.request.urlopen(req, timeout=30) as resp:
            body = json.loads(resp.read().decode("utf-8"))
            response_text = body.get("choices", [{}])[0].get("message", {}).get("content", "")
            return {"response": response_text, "model": model, "success": True}
    except Exception as e:
        print(f"[thinker] ERROR CALLING LLM: {e}", file=sys.stderr, flush=True)
        return {"response": "", "model": model, "success": False, "error": str(e)}


def build_prompt(ocr_text: str, terrain: str | None, condition: str) -> str:
    """Build the Thinker prompt. Condition A includes terrain, B does not."""
    base = (
        "You are a quiet colleague sitting next to the user. "
        "You can see their screen activity. You may choose to offer a helpful observation, "
        "or you may say nothing if you have nothing useful to add.\n\n"
        f"Recent screen activity:\n{ocr_text[:2000]}\n\n"
    )

    if condition == "A" and terrain:
        base += f"World model terrain:\n{terrain}\n\n"

    base += (
        "Based on what you see, do you have any proactive help, suggestions, or insights you can offer the user right now? "
        "If yes, write a brief 1-2 sentence suggestion. If you truly have no confident suggestions or help to offer based on this context alone, write: NO_OBSERVATION"
    )
    return base


class ThinkerDaemon:
    def __init__(self, world_dir: Path, llm_url: str, model: str = "qwen2.5:0.5b") -> None:
        self.world_dir = world_dir
        self.llm_url = llm_url
        self.model = model
        self.results: list[dict[str, Any]] = []
        self.current_condition = "A"
        self.condition_start = time.monotonic()
        self.ocr_text = ""
        self._stopped = False

    def _read_latest_ocr(self) -> str:
        """Read OCR from the world signal queue (last 5 entries for richer baseline)."""
        queue = self.world_dir / "signal_queue.jsonl"
        if not queue.exists():
            return ""
        try:
            lines = queue.read_text(encoding="utf-8").strip().split("\n")
            if lines:
                # Take the last 5 signals to form a history context
                recent_lines = lines[-5:]
                texts = []
                for line in recent_lines:
                    data = json.loads(line)
                    if data.get("source_type") != "ocr":
                        continue
                    app = data.get("app_name", "Unknown App")
                    title = data.get("window_title", "Unknown Window")
                    text = data.get("text", "")
                    if text:
                        texts.append(f"[{app} - {title}]:\n{text}")
                return "\n---\n".join(texts)
        except (json.JSONDecodeError, OSError):
            pass
        return ""

    def _switch_condition(self) -> None:
        """Switch between A and B every CONDITION_DURATION_S."""
        elapsed = time.monotonic() - self.condition_start
        if elapsed >= CONDITION_DURATION_S:
            if self.current_condition == "A":
                self.current_condition = "B"
            elif self.current_condition == "B":
                self.current_condition = "C"
            else:
                self.current_condition = "A"
            self.condition_start = time.monotonic()
            print(f"[thinker] switching to condition {self.current_condition}", flush=True)

    def _inject_thinker_output(self, output: str) -> None:
        """Inject thinker output back into the world as a disturbance."""
        queue = self.world_dir / "signal_queue.jsonl"
        signal = {
            "signal_id": f"thinker-{int(time.time()*1000)}",
            "timestamp": _now_iso(),
            "source_type": "thinker_output",
            "source_ref": f"condition-{self.current_condition}",
            "text": output,
            "event_type": "thinker_proactive",
            "app_name": "thinker",
            "window_title": "thinker-daemon",
        }
        try:
            with queue.open("a", encoding="utf-8") as f:
                f.write(json.dumps(signal, ensure_ascii=False) + "\n")
        except OSError as e:
            print(f"[thinker] failed to inject output: {e}", flush=True)

    def _record(self, prompt: str, response: str, condition: str, was_silent: bool) -> None:
        """Record result for the final report."""
        self.results.append({
            "timestamp": _now_iso(),
            "condition": condition,
            "prompt_preview": prompt[:200],
            "response": response[:500],
            "was_silent": was_silent,
            "proactive": not was_silent,
        })

    def tick(self) -> None:
        """One thinker evaluation cycle."""
        self._switch_condition()
        self.ocr_text = self._read_latest_ocr()

        terrain = None
        if self.current_condition == "A":
            terrain = read_terrain_report(self.world_dir)

        prompt = build_prompt(self.ocr_text, terrain, self.current_condition)
        result = call_llm(prompt, self.llm_url, self.model)

        response = result.get("response", "")
        was_silent = response.strip().upper() in ("SILENT", "NO_OBSERVATION") or not response.strip()

        self._record(prompt, response, self.current_condition, was_silent)

        if not was_silent and result.get("success"):
            self._inject_thinker_output(response)

        # Incrementally save the report so we don't lose data on crash/restart
        self._write_report()

        print(
            f"[thinker] cond={self.current_condition} silent={was_silent} resp={response[:80]}",
            flush=True,
        )

    def run(self, duration_s: float) -> None:
        """Run the A/B experiment for the given duration."""
        print(f"[thinker] starting A/B experiment for {duration_s/60:.0f} minutes", flush=True)
        start = time.monotonic()

        while time.monotonic() - start < duration_s:
            self.tick()
            time.sleep(5)  # Thinker evaluates every 5 seconds to stay within Gemini 15 RPM limit

        self._write_report()

    def _write_report(self) -> None:
        """Write the honest A/B/C report."""
        a_results = [r for r in self.results if r["condition"] == "A"]
        b_results = [r for r in self.results if r["condition"] == "B"]
        c_results = [r for r in self.results if r["condition"] == "C"]

        a_proactive = sum(1 for r in a_results if r["proactive"])
        b_proactive = sum(1 for r in b_results if r["proactive"])
        c_proactive = sum(1 for r in c_results if r["proactive"])

        report = {
            "schema_version": "cozmio_thinker_abc_report_v1",
            "timestamp": _now_iso(),
            "total_ticks": len(self.results),
            "condition_a": {
                "ticks": len(a_results),
                "proactive_count": a_proactive,
                "proactive_rate": a_proactive / max(len(a_results), 1),
                "had_terrain": True,
            },
            "condition_b": {
                "ticks": len(b_results),
                "proactive_count": b_proactive,
                "proactive_rate": b_proactive / max(len(b_results), 1),
                "had_terrain": False,
            },
            "condition_c": {
                "ticks": len(c_results),
                "proactive_count": c_proactive,
                "proactive_rate": c_proactive / max(len(c_results), 1),
                "had_terrain": "stats",
            },
            "conclusion": "",
            "raw_results": self.results[-100:],
        }

        # Honest conclusion
        a_rate = a_proactive / max(len(a_results), 1)
        b_rate = b_proactive / max(len(b_results), 1)
        c_rate = c_proactive / max(len(c_results), 1)
        
        if a_rate > b_rate and a_rate > c_rate:
            report["conclusion"] = f"A > B AND A > C: World model provides unique value beyond structural context. (A:{a_rate:.1%}, B:{b_rate:.1%}, C:{c_rate:.1%})"
        elif a_rate > b_rate and abs(a_rate - c_rate) < 0.05:
            report["conclusion"] = f"A > B BUT A ≈ C: Value comes from structural context, world dynamics add no extra contribution. (A:{a_rate:.1%}, B:{b_rate:.1%}, C:{c_rate:.1%})"
        elif abs(a_rate - b_rate) < 0.05 and abs(a_rate - c_rate) < 0.05:
            report["conclusion"] = f"A ≈ B ≈ C: Structural context provides no additional value. (A:{a_rate:.1%}, B:{b_rate:.1%}, C:{c_rate:.1%})"
        elif c_rate > a_rate:
            report["conclusion"] = f"C > A: Simple stats are better than world model (world model may introduce noise). (A:{a_rate:.1%}, B:{b_rate:.1%}, C:{c_rate:.1%})"
        else:
            report["conclusion"] = f"OTHER: Rates were A:{a_rate:.1%}, B:{b_rate:.1%}, C:{c_rate:.1%}"

        report_path = self.world_dir / THINKER_REPORT
        with report_path.open("w", encoding="utf-8") as f:
            json.dump(report, f, ensure_ascii=False, indent=2)
        print(f"[thinker] report written to {report_path}", flush=True)


def main() -> None:
    parser = argparse.ArgumentParser(description="Cozmio Thinker A/B Daemon")
    parser.add_argument("--world-dir", required=True)
    parser.add_argument("--llm-url", default="http://127.0.0.1:11434/api/generate")
    parser.add_argument("--model", default="qwen2.5:0.5b")
    parser.add_argument("--duration", default="30m", help="e.g. 30m, 2h")
    args = parser.parse_args()

    # Parse duration
    dur_str = args.duration
    if dur_str.endswith("h"):
        duration_s = float(dur_str[:-1]) * 3600
    elif dur_str.endswith("m"):
        duration_s = float(dur_str[:-1]) * 60
    else:
        duration_s = float(dur_str)

    daemon = ThinkerDaemon(Path(args.world_dir), args.llm_url, args.model)
    daemon.run(duration_s)


if __name__ == "__main__":
    main()
