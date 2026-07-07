from __future__ import annotations

from latent_world_core.models.reranker import CrossEncoderModel
from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.ranker import (
    RankedAnchor,
    anchor_support_score,
    ensure_null_anchor,
    ranked_output,
)
from latent_world_core.wake_anchor import Anchor
from latent_world_core.wake_evidence import Evidence


class CrossEncoderRanker:
    """Reranks candidate anchors using a cross-encoder model.

    Design constraint (from plan):
        "Cross-Encoder 精度强，但不能全量跑。先召回 Top-K，再 Cross-Encoder 精排。"
        Cross-Encoder is precise but cannot run on the full corpus.
        First retrieve Top-K, then Cross-Encoder reranks.

    This ranker therefore expects *candidates* to already be a pre-filtered
    Top-K list from an earlier retrieval stage (keyword, BM25, dense, or
    hybrid).  It does not perform retrieval itself.

    NULL_ANCHOR decision logic:
        When the cross-encoder model is loaded (real model), the scores are
        raw logits whose distribution depends on the model.  Using an absolute
        threshold of 0 is incorrect because most query-document pairs produce
        positive logits.  Instead, NULL_ANCHOR wins when the top non-null
        candidate's score does not exceed a calibrated threshold
        (``null_threshold``), which defaults to 0 for the heuristic fallback
        (where scores are integer overlap counts) and can be set per-model.

        When the heuristic fallback is active (``CrossEncoderModel.is_fallback``
        is True), scores are integer term-overlap counts, so ``score > 0``
        correctly means "at least one token overlaps", and the default
        null_threshold of 0 preserves existing behavior.
    """

    def __init__(
        self,
        cross_encoder_model: CrossEncoderModel | None = None,
        null_threshold: float | None = None,
    ) -> None:
        if cross_encoder_model is None:
            cross_encoder_model = CrossEncoderModel()
        self._model = cross_encoder_model

        # Default null_threshold: 0 for heuristic fallback (overlap counts),
        # or a per-model value.  When None, we auto-detect from the model.
        if null_threshold is not None:
            self._null_threshold = null_threshold
        elif getattr(self._model, "is_fallback", True):
            # Heuristic scores are integer overlap counts; 0 = no overlap
            self._null_threshold = 0.0
        else:
            # Real cross-encoder logits: use a conservative threshold.
            # Models like bge-reranker-base typically produce scores in [-5, 5];
            # a score below ~0.5 indicates weak relevance.  This is a
            # calibrated default that should be adjusted per model.
            self._null_threshold = 0.5

    def rerank(self, event: Evidence, candidates: list[Anchor]) -> list[RankedAnchor]:
        """Rerank *candidates* against *event* using the cross-encoder.

        Returns a list of RankedAnchor sorted by descending cross-encoder
        score.  NULL_ANCHOR is always included; if no non-null candidate
        scores above the null threshold, NULL_ANCHOR takes rank 1.
        """
        unique_candidates = ensure_null_anchor(candidates)

        non_null = [a for a in unique_candidates if a.id != NULL_ANCHOR.id]

        if not non_null:
            return ranked_output([NULL_ANCHOR], null_first=True)

        # Run cross-encoder on non-null candidates only
        documents = [a.text for a in non_null]
        results = self._model.rerank(event.raw_text, documents)

        # Build ordered anchor list from rerank results
        ordered_anchors: list[Anchor] = [non_null[r.index] for r in results]

        # Check if the top non-null candidate exceeds the null threshold
        top_score = results[0].score if results else 0.0
        top_anchor = ordered_anchors[0] if ordered_anchors else None
        top_support = (
            anchor_support_score(event.raw_text, top_anchor.text)
            if top_anchor is not None
            else 0
        )
        has_relevant_candidate = top_score > self._null_threshold and top_support >= 1

        if not has_relevant_candidate:
            # No candidate is relevant enough; NULL_ANCHOR wins
            ordered_anchors = [NULL_ANCHOR] + ordered_anchors
            return ranked_output(
                ordered_anchors,
                null_first=True,
                null_reason="非空锚点未超过阈值或被否定线索削弱，Null Anchor 胜出。",
            )

        # Append NULL_ANCHOR at the end (it lost to at least one candidate)
        ordered_anchors.append(NULL_ANCHOR)
        return ranked_output(ordered_anchors, null_first=False)
