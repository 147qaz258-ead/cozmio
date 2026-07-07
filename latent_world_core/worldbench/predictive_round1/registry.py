from __future__ import annotations

import argparse
import importlib.util
import json
from typing import Any

from .candidate import BaseCandidate, UnavailableCandidate


REGISTRY_NAMES: tuple[str, ...] = (
    "persistence",
    "markov_window",
    "nearest_neighbor",
    "mean_delta",
    "current_field_dynamics",
    "mlp_delta",
    "gru_mlp",
    "online_gru",
    "torchrl_rssm_real",
)


ALIASES = {
    "markov": "markov_window",
    "nearest": "nearest_neighbor",
    "candidate_a": "current_field_dynamics",
    "torchrl_rssm": "torchrl_rssm_real",
}


def normalize_name(name: str) -> str:
    clean = str(name).strip()
    return ALIASES.get(clean, clean)


def _baseline(name: str, config: dict[str, Any] | None = None) -> BaseCandidate:
    from .baselines import BASELINE_CLASSES

    return BASELINE_CLASSES[name](config=config)


def resolve_candidate(name: str, config: dict[str, Any] | None = None) -> BaseCandidate:
    normalized = normalize_name(name)
    try:
        if normalized in {"persistence", "markov_window", "nearest_neighbor", "mean_delta"}:
            return _baseline(normalized, config)
        if normalized == "current_field_dynamics":
            from .candidate_a import create_candidate

            return create_candidate(config=config)
        if normalized == "mlp_delta":
            from .learned_mlp import create_candidate

            return create_candidate(config=config)
        if normalized == "gru_mlp":
            from .learned_gru import create_candidate

            return create_candidate(config=config)
        if normalized == "online_gru":
            from .online_gru import create_candidate

            return create_candidate(config=config)
        if normalized == "torchrl_rssm_real":
            from .torchrl_rssm_real import create_candidate

            return create_candidate(config=config)
    except Exception as exc:
        return UnavailableCandidate(normalized, f"{normalized} unavailable: {type(exc).__name__}: {exc}")
    raise KeyError(f"unknown candidate: {name}")


def candidate_dependency_status(name: str) -> dict[str, Any]:
    normalized = normalize_name(name)
    if normalized in {"persistence", "markov_window", "nearest_neighbor", "mean_delta"}:
        return {"available": True, "dependency": "standard_library"}
    if normalized == "current_field_dynamics":
        return {"available": True, "dependency": "standard_library_adapter"}
    if normalized in {"mlp_delta", "gru_mlp", "online_gru"}:
        torch_spec = importlib.util.find_spec("torch")
        numpy_spec = importlib.util.find_spec("numpy")
        return {
            "available": torch_spec is not None or numpy_spec is not None,
            "torch_available": torch_spec is not None,
            "numpy_available": numpy_spec is not None,
        }
    if normalized == "torchrl_rssm_real":
        from .torchrl_rssm_real import dependency_status, rssm_contract_status

        status = rssm_contract_status()
        return {"available": status["status"] == "available_and_scored", **dependency_status(), "contract_status": status["status"]}
    return {"available": False, "failure": "unknown candidate"}


def list_candidates() -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    for name in REGISTRY_NAMES:
        candidate = resolve_candidate(name, config={})
        try:
            metadata = candidate.metadata()
        except Exception as exc:
            metadata = {"status": "failed", "failure": f"{type(exc).__name__}: {exc}"}
        deps = candidate_dependency_status(name)
        rows.append({
            "candidate_id": name,
            "display_name": metadata.get("display_name", name),
            "candidate_kind": metadata.get("candidate_kind", ""),
            "transition_model_family": metadata.get("transition_model_family", ""),
            "learned_dynamics": bool(metadata.get("learned_dynamics", False)),
            "online_update_supported": bool(metadata.get("online_update_supported", False)),
            "status": metadata.get("status", "available"),
            "dependency_status": deps,
        })
    return rows


def main() -> None:
    parser = argparse.ArgumentParser(description="Predictive Round 1 candidate registry")
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args()
    if not args.list:
        raise SystemExit("provide --list")
    rows = list_candidates()
    if args.json:
        print(json.dumps(rows, indent=2, sort_keys=True))
        return
    for row in rows:
        print(f"{row['candidate_id']}\t{row['status']}\t{row['display_name']}")


if __name__ == "__main__":
    main()
