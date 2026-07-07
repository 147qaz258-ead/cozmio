"""BM25-based retrieval for Wake Anchor ranking.

BM25 scores are retrieval scores used for ranking and fusion only.
They do NOT represent confidence or intervention-worthiness.
"""
from __future__ import annotations

import re
from dataclasses import dataclass
from pathlib import Path
from typing import List

import bm25s

from latent_world_core.wake_anchor import Anchor
from latent_world_core.wake_evidence import Evidence

TOKEN_RE = re.compile(r"[\w]+", re.UNICODE)


@dataclass(frozen=True)
class RetrievalResult:
    """A single retrieval hit from BM25."""

    anchor_id: str
    score: float
    source: str = "bm25"


def _tokenize(text: str) -> list[str]:
    """Tokenize text into lowercase word tokens."""
    return [token.lower() for token in TOKEN_RE.findall(text)]


class BM25Retriever:
    """Retrieves anchors relevant to an evidence event using BM25 scoring.

    Null Anchor (id="NULL") is never indexed; it participates via the
    ranking layer, not retrieval.
    """

    def __init__(self, index_path: str | Path | None = None) -> None:
        self._index_path = Path(index_path) if index_path is not None else None
        self._bm25: bm25s.BM25 | None = None
        self._anchor_ids: list[str] = []
        self._indexed = False

        if self._index_path is not None and self._index_path.exists():
            self._bm25 = bm25s.BM25.load(
                str(self._index_path), load_corpus=False
            )
            # Load anchor id mapping saved alongside the index
            id_file = self._index_path / "anchor_ids.txt"
            if id_file.exists():
                self._anchor_ids = id_file.read_text(encoding="utf-8").splitlines()
            self._indexed = True

    def index(self, anchors: list[Anchor]) -> None:
        """Index anchor texts into the BM25 index.

        Null Anchors (id="NULL") are excluded from indexing.
        """
        filtered = [a for a in anchors if a.id != "NULL"]
        if not filtered:
            self._bm25 = None
            self._anchor_ids = []
            self._indexed = True
            return

        self._anchor_ids = [a.id for a in filtered]
        corpus = [_tokenize(a.text) for a in filtered]

        self._bm25 = bm25s.BM25()
        self._bm25.index(corpus, show_progress=False)
        self._indexed = True

        if self._index_path is not None:
            self._save_index()

    def retrieve(
        self, event: Evidence, top_k: int = 20
    ) -> list[RetrievalResult]:
        """Retrieve top-k anchors relevant to the given evidence event.

        Returns RetrievalResult objects ordered by descending BM25 score.
        """
        if not self._indexed or self._bm25 is None or not self._anchor_ids:
            return []

        query_tokens = [_tokenize(event.raw_text)]
        results = self._bm25.retrieve(
            query_tokens, k=min(top_k, len(self._anchor_ids)),
            sorted=True, return_as="tuple", show_progress=False,
        )

        output: list[RetrievalResult] = []
        for doc_indices, scores in zip(results.documents, results.scores):
            for idx, score in zip(doc_indices, scores):
                anchor_id = self._anchor_ids[int(idx)]
                output.append(
                    RetrievalResult(anchor_id=anchor_id, score=float(score))
                )

        return output

    def _save_index(self) -> None:
        """Persist BM25 index and anchor id mapping to disk."""
        if self._bm25 is None or self._index_path is None:
            return
        self._index_path.mkdir(parents=True, exist_ok=True)
        self._bm25.save(str(self._index_path), show_progress=False)
        id_file = self._index_path / "anchor_ids.txt"
        id_file.write_text("\n".join(self._anchor_ids), encoding="utf-8")
