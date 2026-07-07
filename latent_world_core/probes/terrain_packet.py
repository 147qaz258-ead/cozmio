from __future__ import annotations

from pathlib import Path

from latent_world_core.probes._stage1_scenario import scenario
from latent_world_core.terrain import build_activity_terrain_packet, write_packet


PACKET_PATH = Path("verification/activity_terrain_packet.json")
REPORT_PATH = Path("verification/terrain_packet_report.json")


def run_probe() -> dict:
    data = scenario()
    packet = build_activity_terrain_packet(
        data["state"],
        prediction_error=data["novel_error"],
        attractor=data["attractor"],
        path_report=data["path_second"],
        pressure=data["pressure"],
        evidence_refs=data["evidence_refs"],
    )
    return write_packet(packet, PACKET_PATH, REPORT_PATH)


def main() -> None:
    report = run_probe()
    for key, value in report.items():
        if key.endswith("_path"):
            continue
        text = str(value).lower() if isinstance(value, bool) else str(value)
        print(f"{key}={text}")
    failed = [key for key in ["activity_terrain_packet_created", "pressure_readout_created"] if not report.get(key)]
    if report.get("activity_regions_count", 0) <= 0:
        failed.append("activity_regions_count")
    if report.get("evidence_refs_count", 0) <= 0:
        failed.append("evidence_refs_count")
    if report.get("task_report_created") is not False:
        failed.append("task_report_created")
    if report.get("evidence_drives_attractor") is not False:
        failed.append("evidence_drives_attractor")
    if failed:
        raise SystemExit(f"terrain_packet_failed={','.join(failed)}")


if __name__ == "__main__":
    main()

