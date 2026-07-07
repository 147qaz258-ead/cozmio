from __future__ import annotations

from typing import Any

from .rollout import ModelHypothesis, hypothesis_from_packet
from .prediction import RolloutCandidate


class MockTerrainThinker:
    def propose(self, packet: dict[str, Any], candidates: list[RolloutCandidate]) -> ModelHypothesis:
        return hypothesis_from_packet(packet, candidates)

