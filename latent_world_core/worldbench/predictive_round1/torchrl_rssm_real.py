from __future__ import annotations

import importlib.util
from pathlib import Path
from typing import Any, Iterable

from .candidate import BaseCandidate, UnavailableCandidate, make_failure_record, manifest_payload, write_json


CANDIDATE_ID = "torchrl_rssm_real"
DISPLAY_NAME = "TorchRL RSSM Real"


def dependency_status() -> dict[str, Any]:
    torch_spec = importlib.util.find_spec("torch")
    torchrl_spec = importlib.util.find_spec("torchrl")
    return {
        "torch_available": torch_spec is not None,
        "torch_origin": str(torch_spec.origin) if torch_spec and torch_spec.origin else "",
        "torchrl_available": torchrl_spec is not None,
        "torchrl_origin": str(torchrl_spec.origin) if torchrl_spec and torchrl_spec.origin else "",
    }


def rssm_contract_status() -> dict[str, Any]:
    deps = dependency_status()
    if not deps["torchrl_available"]:
        return {
            "candidate_id": CANDIDATE_ID,
            "status": "dependency_unavailable",
            "reason": "torchrl is not installed",
            "dependency_status": deps,
        }
    return {
        "candidate_id": CANDIDATE_ID,
        "status": "adapter_mismatch",
        "reason": "Round 1 transitions do not provide reward/action semantics; RSSM slot remains blocked until prior/posterior/reconstruction losses are wired without inventing missing semantics.",
        "dependency_status": deps,
        "required_losses": ["prior_transition_loss", "posterior_transition_loss", "reconstruction_loss"],
        "mean_delta_allowed": False,
    }


class TorchRLRSSMRealCandidate(BaseCandidate):
    candidate_id = CANDIDATE_ID
    candidate_kind = "learned_offline"
    transition_model_family = "rssm_prior_posterior_reconstruction"
    learned_dynamics = True
    online_update_supported = False

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.status = rssm_contract_status()
        self.failure_ref = ""

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None, config: dict[str, Any] | None = None) -> dict[str, Any]:
        del train, validation, config
        self.failure_ref = str(write_json(self.artifact_dir / "candidate_outputs" / f"{self.candidate_id}_failure.json", self.status))
        self._manifest = self.metadata()
        return self._manifest

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        del sample
        raise RuntimeError(self.status["reason"])

    def metadata(self) -> dict[str, Any]:
        outcome = str(self.status["status"])
        return manifest_payload(
            candidate_id=self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            learned_dynamics=True,
            online_update_supported=False,
            status=outcome,
            extra={
                "display_name": DISPLAY_NAME,
                "allowed_outcome": outcome,
                "failure_ref": self.failure_ref,
                "dependency_status": self.status.get("dependency_status", {}),
                "rssm_contract": "requires prior/posterior transition and reconstruction losses",
                "mean_delta_adapter": False,
                "failure_record": make_failure_record(self.candidate_id, "fit_offline", self.status["reason"], self.status),
            },
        )


def create_candidate(config: dict[str, Any] | None = None) -> BaseCandidate:
    status = rssm_contract_status()
    if status["status"] == "dependency_unavailable":
        candidate = TorchRLRSSMRealCandidate(config=config)
        return candidate
    return TorchRLRSSMRealCandidate(config=config)


def unavailable_candidate() -> UnavailableCandidate:
    status = rssm_contract_status()
    return UnavailableCandidate(CANDIDATE_ID, str(status["reason"]), metadata=status)
