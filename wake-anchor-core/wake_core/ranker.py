from __future__ import annotations

from dataclasses import dataclass

from wake_core.anchor import Anchor
from wake_core.context_projection import ContextProjection
from wake_core.evidence import Evidence
from wake_core.null_anchor import NULL_ANCHOR
from wake_core.retrieval import keyword_overlap, token_counts


@dataclass(frozen=True)
class RankedAnchor:
    anchor_id: str
    rank: int
    reason_text: str


class WakeRanker:
    def rank(
        self,
        event: Evidence,
        context: ContextProjection,
        candidates: list[Anchor],
    ) -> list[RankedAnchor]:
        unique_candidates = ensure_null_anchor(candidates)
        event_tokens = token_counts(event.raw_text)
        non_null_counts = {
            anchor.id: keyword_overlap(event_tokens, token_counts(anchor.text))
            for anchor in unique_candidates
            if anchor.id != NULL_ANCHOR.id
        }
        if not non_null_counts or max(non_null_counts.values()) < 1:
            ordered = [NULL_ANCHOR] + [anchor for anchor in unique_candidates if anchor.id != NULL_ANCHOR.id]
            return ranked_output(ordered, null_first=True)

        ordered = sorted(
            unique_candidates,
            key=lambda anchor: (
                -keyword_overlap(event_tokens, token_counts(anchor.text)),
                anchor.id == NULL_ANCHOR.id,
                anchor.id,
            ),
        )
        return ranked_output(ordered, null_first=False)


def ensure_null_anchor(candidates: list[Anchor]) -> list[Anchor]:
    seen: set[str] = set()
    unique: list[Anchor] = []
    for anchor in candidates:
        if anchor.id not in seen:
            seen.add(anchor.id)
            unique.append(anchor)
    if NULL_ANCHOR.id not in seen:
        unique.append(NULL_ANCHOR)
    return unique


def ranked_output(anchors: list[Anchor], null_first: bool) -> list[RankedAnchor]:
    ranked: list[RankedAnchor] = []
    for index, anchor in enumerate(anchors, start=1):
        if anchor.id == NULL_ANCHOR.id and null_first:
            reason = "没有非空锚点与事件形成词面重合，Null Anchor 胜出。"
        elif anchor.id == NULL_ANCHOR.id:
            reason = "Null Anchor 参与竞争但没有排在首位。"
        else:
            reason = "事件文本与该锚点文本存在关键词重合。"
        ranked.append(RankedAnchor(anchor_id=anchor.id, rank=index, reason_text=reason))
    return ranked
