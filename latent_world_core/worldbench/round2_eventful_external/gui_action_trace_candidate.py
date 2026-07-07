from __future__ import annotations

from typing import Any, Iterable

from .baselines import BaseCandidate, make_manifest, make_prediction, state_from_sample
from .gui_action_trace_probe import ALLOWED_ACTIONS


class GUIActionTraceCandidate(BaseCandidate):
    candidate_id = "gui_action_trace"
    candidate_kind = "external_gui_trace"
    transition_model_family = "read_only_gui_action_trace"

    def __init__(self, config: dict[str, Any] | None = None) -> None:
        super().__init__(config)
        self.rp0_integrated = bool(self.config.get("rp0_integrated"))

    def fit_offline(self, train: Iterable[dict[str, Any]], validation: Iterable[dict[str, Any]] | None = None) -> dict[str, Any]:
        del validation
        self.train_rows_seen = sum(1 for _ in train)
        return self.metadata()

    def predict_before_update(self, sample: dict[str, Any]) -> dict[str, Any]:
        action = "inspect_ref" if isinstance(sample.get("observation_t"), dict) and sample["observation_t"].get("visual_ref") else "no_action"
        trace = [{"action": action, "ref": sample.get("transition_id"), "executed": False}]
        record = make_prediction(
            self.candidate_id,
            sample,
            state_from_sample(sample),
            diagnostics={"actions": trace, "allowed_actions": sorted(ALLOWED_ACTIONS), "desktop_control_executed": False, "not_a_predictive_candidate": True},
        )
        record["action_trace"] = trace
        record["proposed_action_trace"] = trace
        record["read_only"] = True
        record["predictive_candidate"] = False
        return record

    def metadata(self) -> dict[str, Any]:
        return make_manifest(
            self.candidate_id,
            candidate_kind=self.candidate_kind,
            transition_model_family=self.transition_model_family,
            status="available" if self.rp0_integrated else "blocked_by_rp0",
            integrated=self.rp0_integrated,
            external_project="openhands_or_agent_s_or_browser_use",
            extra={"allowed_actions": sorted(ALLOWED_ACTIONS), "train_rows_seen": self.train_rows_seen},
        )
