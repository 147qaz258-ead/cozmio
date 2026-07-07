from __future__ import annotations

import argparse
import importlib.util
from typing import Any

from .candidate import Candidate, UnavailableCandidate


REGISTRY_NAMES: tuple[str, ...] = (
    "persistence",
    "markov",
    "nearest",
    "candidate_a",
    "torchrl_rssm",
)


def _baseline(name: str) -> Candidate:
    from .baselines import BASELINE_CLASSES

    return BASELINE_CLASSES[name]()


def resolve_candidate(name: str, config: dict[str, Any] | None = None) -> Candidate:
    if name in {"persistence", "markov", "nearest"}:
        return _baseline(name)
    if name == "candidate_a":
        try:
            from .candidate_a import CandidateA

            return CandidateA(config=config or {})
        except Exception as exc:
            return UnavailableCandidate(name, f"candidate_a adapter unavailable: {type(exc).__name__}: {exc}")
    if name == "torchrl_rssm":
        try:
            from .torchrl_rssm import TorchRLRSSMCandidate

            return TorchRLRSSMCandidate(config=config or {})
        except Exception as exc:
            return UnavailableCandidate(name, f"torchrl_rssm adapter unavailable: {type(exc).__name__}: {exc}")
    raise KeyError(f"unknown candidate: {name}")


def list_candidates() -> list[dict[str, Any]]:
    rows: list[dict[str, Any]] = []
    for name in REGISTRY_NAMES:
        if name in {"persistence", "markov", "nearest"}:
            candidate = resolve_candidate(name)
            metadata = candidate.metadata()
        elif name == "candidate_a":
            module = importlib.util.find_spec("latent_world_core.worldbench.open_source_bakeoff.candidate_a")
            metadata = {
                "available": module is not None,
                "display_name": "Candidate A: Cozmio Field Prototype",
                "failure": "" if module is not None else "candidate_a adapter module missing",
            }
        else:
            module = importlib.util.find_spec("latent_world_core.worldbench.open_source_bakeoff.torchrl_rssm")
            torchrl = importlib.util.find_spec("torchrl")
            metadata = {
                "available": module is not None and torchrl is not None,
                "display_name": "TorchRL RSSM",
                "failure": "" if torchrl is not None else "torchrl dependency unavailable",
            }
        rows.append({
            "candidate_id": name,
            "available": bool(metadata.get("available", False)),
            "display_name": metadata.get("display_name", name),
            "failure": metadata.get("failure", ""),
        })
    return rows


def main() -> None:
    parser = argparse.ArgumentParser(description="Bakeoff candidate registry")
    parser.add_argument("--list", action="store_true")
    args = parser.parse_args()
    if not args.list:
        raise SystemExit("provide --list")
    for row in list_candidates():
        state = "available" if row["available"] else "unavailable"
        detail = f" - {row['failure']}" if row["failure"] else ""
        print(f"{row['candidate_id']}\t{state}\t{row['display_name']}{detail}")


if __name__ == "__main__":
    main()
