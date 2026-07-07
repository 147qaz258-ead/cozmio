from __future__ import annotations

from latent_world_core.probes._stage1_scenario import scenario


def main() -> None:
    prediction = scenario()["prediction"]
    print("prediction_created=true")
    print("semantic_rule_used=false")
    print("task_prediction=false")
    print(f"confidence={prediction.confidence}")
    print(f"next_region_size={len(prediction.next_active_region)}")


if __name__ == "__main__":
    main()

