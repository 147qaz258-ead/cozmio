from __future__ import annotations

from latent_world_core.replay import run_replay_sequence


def main() -> None:
    report = run_replay_sequence(ticks=300).to_report()
    print("replay_sequence_created=true")
    for key in ["energy_not_exploded", "noise_decayed", "stable_context_retained", "repeated_path_deepened", "novel_event_error_spike"]:
        print(f"{key}={str(report[key]).lower()}")


if __name__ == "__main__":
    main()

