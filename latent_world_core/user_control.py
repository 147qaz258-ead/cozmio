from __future__ import annotations

import json
from dataclasses import dataclass
from pathlib import Path
from typing import Optional

from latent_world_core.anchor_registry import AnchorRegistry
from latent_world_core.wake_anchor import Anchor, LifecycleState
from latent_world_core.wake_decision import WakeDecision
from latent_world_core.wake_evidence import Evidence
from latent_world_core.ranker import RankedAnchor


@dataclass(frozen=True)
class DecisionTrace:
    decision: WakeDecision
    event: Evidence
    ranked_candidates: list[RankedAnchor]
    null_anchor_position: int
    user_verdict: Optional[str] = None


class UserControl:
    """User-facing control surface for Wake Core (spec S16.3)."""

    def __init__(self, anchor_registry: AnchorRegistry, output_dir: Path) -> None:
        self._registry = anchor_registry
        self._output_dir = output_dir
        self._paused = False
        self._decisions: dict[str, WakeDecision] = {}
        self._decision_events: dict[str, Evidence] = {}
        self._decision_ranked: dict[str, list[RankedAnchor]] = {}
        self._decision_verdicts: dict[str, str] = {}
        self._revoked_decisions: set[str] = set()
        self._action_log_path = output_dir / "user_actions.jsonl"
        output_dir.mkdir(parents=True, exist_ok=True)

    # -- internal: record a decision for later trace lookup --

    def record_decision(
        self,
        decision: WakeDecision,
        event: Evidence,
        ranked: list[RankedAnchor],
    ) -> None:
        """Store a decision so the user can later query its trace."""
        self._decisions[decision.id] = decision
        self._decision_events[decision.id] = event
        self._decision_ranked[decision.id] = list(ranked)

    # -- 6 user controls --

    def disable_anchor_kind(self, kind: str) -> list[Anchor]:
        """1. Expire all anchors of the given kind."""
        anchors = self._registry.query(kind=kind)
        updated: list[Anchor] = []
        for anchor in anchors:
            if anchor.lifecycle_state != LifecycleState.EXPIRED.value:
                expired = self._registry.transition(anchor.id, LifecycleState.EXPIRED)
                updated.append(expired)
        self._log_action("disable_anchor_kind", {"kind": kind, "count": len(updated)})
        return updated

    def delete_anchor(self, anchor_id: str) -> Anchor:
        """2. Remove an anchor from the registry entirely."""
        anchor = self._registry.get(anchor_id)
        self._registry._anchors.pop(anchor_id, None)
        self._log_action("delete_anchor", {"anchor_id": anchor_id})
        return anchor

    def get_decision_trace(self, decision_id: str) -> DecisionTrace:
        """3. Return full trace for a decision."""
        if decision_id not in self._decisions:
            raise KeyError(f"Unknown decision: {decision_id}")
        decision = self._decisions[decision_id]
        event = self._decision_events[decision_id]
        ranked = self._decision_ranked.get(decision_id, [])
        null_pos = _find_null_position(ranked)
        verdict = self._decision_verdicts.get(decision_id)
        if decision_id in self._revoked_decisions and verdict is None:
            verdict = "revoked"
        return DecisionTrace(
            decision=decision,
            event=event,
            ranked_candidates=ranked,
            null_anchor_position=null_pos,
            user_verdict=verdict,
        )

    def get_winner_anchor(self, decision_id: str) -> Anchor:
        """4. Return the winner anchor for a decision."""
        if decision_id not in self._decisions:
            raise KeyError(f"Unknown decision: {decision_id}")
        decision = self._decisions[decision_id]
        return self._registry.get(decision.winner_anchor_id)

    def revoke_decision(self, decision_id: str) -> None:
        """5. Mark a decision as revoked."""
        if decision_id not in self._decisions:
            raise KeyError(f"Unknown decision: {decision_id}")
        self._revoked_decisions.add(decision_id)
        self._decision_verdicts[decision_id] = "revoked"
        self._log_action("revoke_decision", {"decision_id": decision_id})

    def pause_wake_core(self) -> None:
        """6a. Pause the entire Wake Core."""
        self._paused = True
        self._log_action("pause_wake_core", {})

    def resume_wake_core(self) -> None:
        """6b. Resume the entire Wake Core."""
        self._paused = False
        self._log_action("resume_wake_core", {})

    @property
    def is_paused(self) -> bool:
        return self._paused

    # -- persistence --

    def _log_action(self, action: str, detail: dict) -> None:
        record = {"action": action, **detail}
        try:
            with self._action_log_path.open("a", encoding="utf-8") as fh:
                fh.write(json.dumps(record, ensure_ascii=False) + "\n")
        except OSError:
            pass


def _find_null_position(ranked: list[RankedAnchor]) -> int:
    for i, ra in enumerate(ranked, start=1):
        if ra.anchor_id == "NULL":
            return i
    return -1
