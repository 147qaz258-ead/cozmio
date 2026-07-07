from __future__ import annotations

from latent_world_core.probes._stage1_scenario import scenario


def main() -> None:
    data = scenario()
    trace = data["trace"]
    records = trace.transition_records()
    print("transition_trace_created=true")
    print(f"transition_records={len(records)}")
    print(f"history_len={len(trace.history)}")


if __name__ == "__main__":
    main()

