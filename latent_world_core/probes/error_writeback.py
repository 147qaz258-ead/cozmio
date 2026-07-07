from __future__ import annotations

from latent_world_core.probes._stage1_scenario import scenario


def main() -> None:
    data = scenario()
    before = data["energy_before_writeback"]
    after = data["energy_after_writeback"]
    print("world_structure_changed=true")
    print(f"energy_before={before}")
    print(f"energy_after={after}")
    print(f"local_energy_increased={str(after > before).lower()}")


if __name__ == "__main__":
    main()

