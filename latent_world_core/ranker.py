from __future__ import annotations

from collections import Counter
from dataclasses import dataclass

from latent_world_core.wake_anchor import Anchor
from latent_world_core.context_projection import ContextProjection
from latent_world_core.wake_evidence import Evidence
from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.retrieval import keyword_overlap, token_counts, tokenize


NEGATION_CUES = frozenset({"not", "no", "never", "without"})
NEGATION_LOOKBACK_TOKENS = 5
LOW_INFORMATION_TOKENS = frozenset({
    "a",
    "an",
    "and",
    "are",
    "as",
    "at",
    "about",
    "be",
    "been",
    "but",
    "by",
    "for",
    "from",
    "in",
    "into",
    "is",
    "it",
    "note",
    "notes",
    "of",
    "on",
    "or",
    "said",
    "says",
    "that",
    "the",
    "this",
    "to",
    "was",
    "were",
    "with",
})


@dataclass(frozen=True)
class RankedAnchor:
    anchor_id: str
    rank: int
    reason_text: str


class WakeRanker:
    def __init__(self, mode: str = "baseline-eval") -> None:
        if mode not in ("baseline-eval", "production-mainline"):
            raise ValueError(f"Unknown WakeRanker mode: {mode}")
        self.mode = mode

    def rank(
        self,
        event: Evidence,
        context: ContextProjection,
        candidates: list[Anchor],
    ) -> list[RankedAnchor]:
        unique_candidates = ensure_null_anchor(candidates)
        event_tokens = token_counts(event.raw_text)
        non_null_scores = {
            anchor.id: anchor_support_score(event.raw_text, anchor.text, event_tokens)
            for anchor in unique_candidates
            if anchor.id != NULL_ANCHOR.id
        }
        null_reason = _null_reason(non_null_scores)
        if not non_null_scores or max(non_null_scores.values()) < 1:
            ordered = [NULL_ANCHOR] + [anchor for anchor in unique_candidates if anchor.id != NULL_ANCHOR.id]
            return ranked_output(ordered, null_first=True, mode=self.mode, null_reason=null_reason)

        ordered = sorted(
            unique_candidates,
            key=lambda anchor: (
                -anchor_support_score(event.raw_text, anchor.text, event_tokens),
                anchor.id == NULL_ANCHOR.id,
                anchor.id,
            ),
        )
        return ranked_output(ordered, null_first=False, mode=self.mode)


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


def anchor_support_score(
    event_text: str,
    anchor_text: str,
    event_tokens: Counter[str] | None = None,
) -> int:
    if event_tokens is None:
        event_tokens = informative_token_counts(event_text)
    overlap = keyword_overlap(event_tokens, informative_token_counts(anchor_text))
    negated_overlap = negated_keyword_overlap(event_text, anchor_text)
    return overlap - (2 * negated_overlap)


def negated_keyword_overlap(event_text: str, anchor_text: str) -> int:
    event_token_list = tokenize(event_text)
    anchor_terms = set(informative_token_counts(anchor_text).keys())
    if not event_token_list or not anchor_terms:
        return 0

    negated = 0
    for index, token in enumerate(event_token_list):
        if token not in anchor_terms:
            continue
        window = event_token_list[max(0, index - NEGATION_LOOKBACK_TOKENS):index]
        if _has_active_negation_cue(window):
            negated += 1
    return negated


def informative_token_counts(text: str) -> Counter[str]:
    return Counter(token for token in tokenize(text) if token not in LOW_INFORMATION_TOKENS)


def _has_active_negation_cue(tokens: list[str]) -> bool:
    for index, token in enumerate(tokens):
        if token not in NEGATION_CUES:
            continue
        next_token = tokens[index + 1] if index + 1 < len(tokens) else ""
        if token == "not" and next_token == "only":
            continue
        return True
    return False


def _null_reason(non_null_scores: dict[str, int]) -> str:
    if non_null_scores and max(non_null_scores.values()) < 1:
        return "否定线索覆盖了主要重合词，非空锚点的机械支持不足，Null Anchor 胜出。"
    return "没有非空锚点与事件形成词面重合，Null Anchor 胜出。"


def ranked_output(
    anchors: list[Anchor],
    null_first: bool,
    mode: str = "baseline-eval",
    null_reason: str | None = None,
) -> list[RankedAnchor]:
    ranked: list[RankedAnchor] = []
    for index, anchor in enumerate(anchors, start=1):
        if anchor.id == NULL_ANCHOR.id and null_first:
            reason = null_reason or "没有非空锚点与事件形成词面重合，Null Anchor 胜出。"
        elif anchor.id == NULL_ANCHOR.id:
            reason = "Null Anchor 参与竞争但没有排在首位。"
        elif mode == "production-mainline":
            reason = "该锚点进入候选排序；等待真实证据链裁决是否出场。"
        else:
            reason = "事件文本与该锚点文本存在关键词重合。"
        ranked.append(RankedAnchor(anchor_id=anchor.id, rank=index, reason_text=reason))
    return ranked
