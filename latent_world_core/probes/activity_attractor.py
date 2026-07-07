from __future__ import annotations

from latent_world_core.probes._stage1_scenario import scenario


def main() -> None:
    attractor = scenario()["attractor"]
    print(f"attractor_candidate_created={str(attractor is not None).lower()}")
    if attractor is not None:
        print(f"trajectory_variance_before={attractor.trajectory_variance_before}")
        print(f"trajectory_variance_after={attractor.trajectory_variance_after}")
        print(f"trajectory_variance_after_lt_before={str(attractor.trajectory_variance_after < attractor.trajectory_variance_before).lower()}")
    print("semantic_cluster_used=false")
    print("task_label_created=false")


if __name__ == "__main__":
    main()

