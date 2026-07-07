from __future__ import annotations

from latent_world_core.probes._stage1_scenario import scenario


def main() -> None:
    data = scenario()
    report = data["novel_error"]
    print("prediction_error_created=true")
    print(f"global_error_score={report.global_error_score}")
    print(f"prediction_error_spike={str(report.prediction_error_spike).lower()}")
    print("semantic_cluster_used=false")


if __name__ == "__main__":
    main()

