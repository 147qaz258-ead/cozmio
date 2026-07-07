from __future__ import annotations

import re
from collections import Counter
from dataclasses import dataclass
from typing import List


@dataclass(frozen=True)
class RerankResult:
    """Single document result from a cross-encoder reranking pass."""

    index: int
    score: float
    text: str


class CrossEncoderModel:
    """Wrapper around sentence_transformers CrossEncoder with heuristic fallback.

    Tries to load a CrossEncoder model from sentence_transformers.  If the
    library or model is unavailable, falls back to a term-overlap heuristic
    so that the reranking pipeline can still be exercised in tests and offline
    environments.
    """

    def __init__(self, model_name: str = "BAAI/bge-reranker-base") -> None:
        self.model_name = model_name
        self._model = None
        self._fallback = False

        try:
            from sentence_transformers import CrossEncoder

            self._model = CrossEncoder(model_name)
            return
        except Exception:
            pass

        self._fallback = True

    @property
    def is_fallback(self) -> bool:
        return self._fallback

    def rerank(self, query: str, documents: List[str]) -> List[RerankResult]:
        """Rerank *documents* with respect to *query*.

        Returns results sorted by descending score (highest relevance first).
        """
        if not documents:
            return []

        if self._fallback:
            return self._heuristic_rerank(query, documents)

        raw_results = self._model.rank(query, documents)
        return [
            RerankResult(index=r["corpus_id"], score=r["score"], text=documents[r["corpus_id"]])
            for r in raw_results
        ]

    # ------------------------------------------------------------------
    # Heuristic fallback — term overlap scoring
    # ------------------------------------------------------------------

    def _heuristic_rerank(self, query: str, documents: List[str]) -> List[RerankResult]:
        """Score documents by term overlap with the query, then sort descending."""
        query_tokens = _token_counts(query)
        scored: list[tuple[int, float, str]] = []
        for idx, doc in enumerate(documents):
            doc_tokens = _token_counts(doc)
            overlap = sum(
                min(query_tokens[t], doc_tokens[t]) for t in query_tokens.keys() & doc_tokens.keys()
            )
            scored.append((idx, float(overlap), doc))

        scored.sort(key=lambda x: -x[1])
        return [RerankResult(index=idx, score=s, text=t) for idx, s, t in scored]


_TOKEN_RE = re.compile(r"[\w]+", re.UNICODE)


def _token_counts(text: str) -> Counter[str]:
    return Counter(token.lower() for token in _TOKEN_RE.findall(text))
