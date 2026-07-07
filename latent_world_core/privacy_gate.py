from __future__ import annotations

import logging
from typing import Sequence

from latent_world_core.wake_evidence import Evidence

logger = logging.getLogger(__name__)

# Privacy level ordering: local_only < can_embed < can_send_remote
_PRIVACY_ORDER = {"local_only": 0, "can_embed": 1, "can_send_remote": 2}

# Action -> minimum privacy level required
_ACTION_MIN_LEVEL = {
    "embed": "can_embed",
    "send_remote": "can_send_remote",
    "show_to_user": "local_only",
}


class PrivacyGate:
    """Enforces privacy-level constraints on Evidence objects.

    Red line: local_only evidence MUST NOT be sent to a remote model.
    Violating this rule is a system error.
    """

    @staticmethod
    def check(evidence: Evidence, action: str) -> bool:
        """Return True if *evidence* is allowed to perform *action*.

        If the evidence privacy_level is insufficient, the evidence is
        silently skipped (no exception) and a log entry is recorded.
        """
        min_level_name = _ACTION_MIN_LEVEL.get(action)
        if min_level_name is None:
            logger.warning("unknown action %r, denying by default", action)
            return False

        evidence_level = _PRIVACY_ORDER.get(evidence.privacy_level)
        required_level = _PRIVACY_ORDER.get(min_level_name)

        if evidence_level is None:
            logger.warning(
                "unknown privacy_level %r on evidence %s, denying",
                evidence.privacy_level,
                evidence.id,
            )
            return False

        if evidence_level < required_level:
            logger.info(
                "privacy gate: evidence %s (privacy_level=%s) denied action %r "
                "(requires %s)",
                evidence.id,
                evidence.privacy_level,
                action,
                min_level_name,
            )
            return False

        return True

    @staticmethod
    def filter_evidences(
        evidences: Sequence[Evidence], action: str
    ) -> list[Evidence]:
        """Return only the evidences that are allowed to perform *action*."""
        return [ev for ev in evidences if PrivacyGate.check(ev, action)]
