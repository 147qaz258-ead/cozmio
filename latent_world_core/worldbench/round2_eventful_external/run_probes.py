from __future__ import annotations

import argparse
from pathlib import Path
from typing import Any

from .baselines import now_iso, stable_hash, write_json, write_jsonl
from .gui_action_trace_probe import run_probe as run_gui_probe
from .torchrl_rssm_probe import run_probe as run_torchrl_probe


def sealed_probe_rows() -> list[dict[str, Any]]:
    rows = [
        {
            "schema_version": "cozmio_round2_eventful_external_sealed_probe_input_v1",
            "transition_id": "sealed-probe-001",
            "observation_t": {"window_title": "Cozmio Worldbench", "process_name": "cozmio.exe", "ocr_text_sample": "Round 2 probe", "visual_ref": "visual/probe_001.png"},
            "state_t": {"round2_vector": [0.1, 0.2, 0.3], "energy": 0.4},
            "timestamps": {"observed_at": "2026-06-14T00:00:00Z"},
        },
        {
            "schema_version": "cozmio_round2_eventful_external_sealed_probe_input_v1",
            "transition_id": "sealed-probe-002",
            "observation_t": {"window_title": "Editor", "process_name": "code.exe", "ocr_text_sample": "", "visual_ref": ""},
            "state_t": {"round2_vector": [0.2, 0.1, 0.5], "energy": 0.2},
            "timestamps": {"observed_at": "2026-06-14T00:00:01Z"},
        },
    ]
    return [{**row, "sealed_input_hash": stable_hash(row)} for row in rows]


def run_pretrained_probe(sealed_inputs_path: Path, out_dir: Path) -> dict[str, Any]:
    import importlib.util

    from .baselines import read_jsonl

    rows = read_jsonl(sealed_inputs_path)
    sentence_spec = importlib.util.find_spec("sentence_transformers")
    transformers_spec = importlib.util.find_spec("transformers")
    output_path = out_dir / "probe_outputs" / "pretrained_embedding_sequence.jsonl"
    result_path = out_dir / "probe_results" / "pretrained_embedding_sequence.json"
    write_jsonl(
        output_path,
        [
            {
                "candidate_id": "pretrained_embedding_sequence",
                "transition_id": row.get("transition_id"),
                "sealed_input_hash": stable_hash(row),
                "status": "skipped_by_config",
                "fallback_is_external_success": False,
            }
            for row in rows[:3]
        ],
    )
    result = {
        "candidate_id": "pretrained_embedding_sequence",
        "probe_kind": "external_availability",
        "status": "skipped_by_config",
        "integrated": False,
        "imported": bool(sentence_spec or transformers_spec),
        "sealed_input_consumed": bool(rows),
        "artifact_path": str(output_path),
        "result_path": str(result_path),
        "created_at": now_iso(),
        "reason": "local embedding packages may be importable, but model loading is disabled for the skeleton; fallback is explicit metadata",
        "dependency_status": {
            "sentence_transformers_imported": sentence_spec is not None,
            "sentence_transformers_origin": str(sentence_spec.origin) if sentence_spec and sentence_spec.origin else "",
            "transformers_imported": transformers_spec is not None,
            "transformers_origin": str(transformers_spec.origin) if transformers_spec and transformers_spec.origin else "",
        },
    }
    write_json(result_path, result)
    return result


def run_all_probes(out_dir: Path) -> dict[str, Any]:
    out_dir.mkdir(parents=True, exist_ok=True)
    sealed_path = out_dir / "sealed_probe_inputs.jsonl"
    rows = sealed_probe_rows()
    write_jsonl(sealed_path, rows)
    manifest = {
        "schema_version": "cozmio_round2_external_candidate_probe_manifest_v1",
        "created_at": now_iso(),
        "sealed_probe_inputs": str(sealed_path),
        "probe_count": 3,
        "rp0_gate": "integrated requires imported + sealed input consumed + verifier-readable artifact + official verifier pass",
    }
    write_json(out_dir / "external_candidate_probe_manifest.json", manifest)
    results = {
        "torchrl_rssm": run_torchrl_probe(sealed_path, out_dir),
        "pretrained_embedding_sequence": run_pretrained_probe(sealed_path, out_dir),
        "gui_action_trace": run_gui_probe(sealed_path, out_dir),
    }
    write_json(out_dir / "probe_run_summary.json", {"created_at": now_iso(), "results": results})
    return results


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--out", default="verification/worldbench/round2_eventful_external/probes")
    parser.add_argument("--source-round1", default="")
    parser.add_argument("--candidates", default="")
    args = parser.parse_args()
    del args.source_round1, args.candidates
    run_all_probes(Path(args.out))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
