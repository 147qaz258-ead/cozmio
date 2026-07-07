from __future__ import annotations

from latent_world_core.probes._stage1_scenario import scenario


def main() -> None:
    data = scenario()
    first = data["path_first"]
    second = data["path_second"]
    print("low_friction_path_created=true")
    print(f"path_energy_after_lt_before={str(second.path_energy_after < first.path_energy_before).lower()}")
    print(f"path_depth_after_gt_before={str(second.path_depth_after > first.path_depth_before).lower()}")
    print("workflow_created=false")


if __name__ == "__main__":
    main()

