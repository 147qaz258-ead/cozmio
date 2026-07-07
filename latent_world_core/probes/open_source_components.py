from __future__ import annotations

from pathlib import Path

from latent_world_core.open_source_probe import run_open_source_probe, write_report


REPORT_PATH = Path("verification/open_source_components_report.json")


def main() -> None:
    report = run_open_source_probe()
    write_report(report, REPORT_PATH)
    aggregate = report.aggregate
    print(f"open_source_components_report={REPORT_PATH}")
    print(f"open_source_components_checked={aggregate['components_checked']}")
    print(f"open_source_components_available={aggregate['components_available']}")
    print(f"open_source_components_unavailable={aggregate['components_unavailable']}")
    print(f"open_source_component_can_encode={aggregate['open_source_component_can_encode']}")
    print(f"open_source_component_can_adapt={aggregate['open_source_component_can_adapt']}")
    print(f"open_source_component_can_reference={aggregate['open_source_component_can_reference']}")
    print(
        "open_source_component_can_define_activity_region="
        f"{aggregate['open_source_component_can_define_activity_region']}"
    )
    print(f"open_source_component_can_define_attractor={aggregate['open_source_component_can_define_attractor']}")
    print(f"open_source_component_can_replace_world_core={aggregate['open_source_component_can_replace_world_core']}")
    print(f"status={report.status}")


if __name__ == "__main__":
    main()
