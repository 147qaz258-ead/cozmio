from __future__ import annotations

from dataclasses import asdict

from latent_world_core.probes._stage1_scenario import scenario


def main() -> None:
    pressure = scenario()["pressure"]
    print("pressure_readout_created=true")
    for key, value in asdict(pressure).items():
        print(f"{key}={value}")
    print("rule_action_output=false")


if __name__ == "__main__":
    main()

