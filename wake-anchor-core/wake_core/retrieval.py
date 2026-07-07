from __future__ import annotations

import re
from collections import Counter

from wake_core.anchor import Anchor, LifecycleState
from wake_core.context_projection import ContextProjection
from wake_core.evidence import Evidence


TOKEN_RE = re.compile(r"[\w]+", re.UNICODE)


class AnchorRetriever:
    def __init__(self, anchor_registry: object | None = None) -> None:
        self.anchor_registry = anchor_registry

    def bind_registry(self, anchor_registry: object) -> None:
        self.anchor_registry = anchor_registry

    def retrieve(
        self,
        event: Evidence,
        context: ContextProjection,
        top_k: int = 10,
    ) -> list[Anchor]:
        anchors = self._candidate_anchors(context)
        event_tokens = token_counts(event.raw_text)
        ranked = sorted(
            anchors,
            key=lambda anchor: (-keyword_overlap(event_tokens, token_counts(anchor.text)), anchor.id),
        )
        return ranked[:top_k]

    def _candidate_anchors(self, context: ContextProjection) -> list[Anchor]:
        seen: set[str] = set()
        candidates: list[Anchor] = []
        for anchor in context.active_anchors:
            if anchor.id not in seen and anchor.id != "NULL":
                seen.add(anchor.id)
                candidates.append(anchor)
        if self.anchor_registry is None:
            return candidates
        for state in (LifecycleState.ACTIVE.value, LifecycleState.PROPOSED.value):
            for anchor in self.anchor_registry.query(lifecycle_state=state):
                if anchor.id not in seen and anchor.id != "NULL":
                    seen.add(anchor.id)
                    candidates.append(anchor)
        return candidates


def tokenize(text: str) -> list[str]:
    return [token.lower() for token in TOKEN_RE.findall(text)]


def token_counts(text: str) -> Counter[str]:
    return Counter(tokenize(text))


def keyword_overlap(left: Counter[str], right: Counter[str]) -> int:
    return sum(min(left[token], right[token]) for token in left.keys() & right.keys())
