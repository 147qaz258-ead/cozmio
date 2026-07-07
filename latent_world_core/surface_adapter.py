from __future__ import annotations

import re
from dataclasses import dataclass
from typing import List

from latent_world_core.wake_decision import WakeDecision
from latent_world_core.wake_anchor import Anchor
from latent_world_core.wake_evidence import Evidence


GENERIC_HELP_PHRASES: List[str] = [
    "要不要帮忙",
    "需要帮忙吗",
    "有什么可以帮你的",
    "需要帮助吗",
    "我能帮你什么",
    "Can I help",
    "Need help",
    "How can I assist",
]

_GENERIC_HELP_PATTERN = re.compile(
    "|".join(re.escape(p) for p in GENERIC_HELP_PHRASES),
    re.IGNORECASE,
)


@dataclass(frozen=True)
class SurfaceIntent:
    """Adapter output: the only shape the frontend may consume."""

    decision_type: str
    winner_anchor_id: str
    message: str
    allowed_actions: List[str]


class SurfaceAdapter:
    """Adapts core-domain WakeDecision into frontend-consumable SurfaceIntent.

    Contract:
    - Input: WakeDecision (only when decision_type = surface produces visible output)
    - Output: SurfaceIntent only
    - Cannot change the winner
    - Cannot select a new Anchor
    - Cannot emit generic help phrases
    - Surface Adapter is an adapter layer, not core domain.
      Frontend consumes SurfaceIntent only; it must not require toast fields on core types.
    """

    def render(
        self,
        decision: WakeDecision,
        event: Evidence,
        anchor: Anchor,
    ) -> SurfaceIntent:
        if decision.decision_type == "null":
            return SurfaceIntent(
                decision_type=decision.decision_type,
                winner_anchor_id=decision.winner_anchor_id,
                message="",
                allowed_actions=[],
            )

        if decision.decision_type == "prepare":
            return SurfaceIntent(
                decision_type=decision.decision_type,
                winner_anchor_id=decision.winner_anchor_id,
                message="",
                allowed_actions=[],
            )

        if decision.decision_type == "surface":
            message = f"基于{anchor.text}，{decision.reason_text}"
            self._assert_no_generic_help(message)
            return SurfaceIntent(
                decision_type=decision.decision_type,
                winner_anchor_id=decision.winner_anchor_id,
                message=message,
                allowed_actions=[],
            )

        # Unknown decision_type: return empty intent
        return SurfaceIntent(
            decision_type=decision.decision_type,
            winner_anchor_id=decision.winner_anchor_id,
            message="",
            allowed_actions=[],
        )

    @staticmethod
    def _assert_no_generic_help(message: str) -> None:
        if _GENERIC_HELP_PATTERN.search(message):
            raise ValueError(
                f"SurfaceAdapter: generic help phrase detected in message: {message!r}"
            )
