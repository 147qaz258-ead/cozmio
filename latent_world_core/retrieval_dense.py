from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path
from typing import List

import faiss
import numpy as np

from latent_world_core.models.embedding import EmbeddingModel
from latent_world_core.wake_anchor import Anchor
from latent_world_core.wake_evidence import Evidence


@dataclass(frozen=True)
class RetrievalResult:
    anchor_id: str
    score: float
    source: str = "dense"


class DenseRetriever:
    """Faiss-based dense retrieval over Anchor embeddings.

    Uses IndexFlatIP with L2-normalized vectors so that inner product equals
    cosine similarity.  Null anchors (id == "NULL") are never indexed.
    """

    def __init__(
        self,
        embedding_model: EmbeddingModel,
        index_path: str | Path | None = None,
    ) -> None:
        self.embedding_model = embedding_model
        self._index_path = Path(index_path) if index_path is not None else None
        self._index: faiss.IndexFlatIP | None = None
        self._anchor_ids: list[str] = []
        self._anchor_texts: list[str] = []

        if self._index_path is not None and self._index_path.exists():
            self._load_index()

    # ------------------------------------------------------------------
    # Indexing
    # ------------------------------------------------------------------

    def index(self, anchors: List[Anchor]) -> None:
        """Build a Faiss index from a list of Anchors.

        Null anchors are silently skipped.
        """
        filtered = [a for a in anchors if a.id != "NULL"]
        if not filtered:
            return

        texts = [a.text for a in filtered]
        ids = [a.id for a in filtered]
        embeddings = self.embedding_model.encode(texts)

        # L2-normalize so inner product == cosine similarity
        embeddings = _l2_normalize(embeddings)

        dim = embeddings.shape[1]
        self._index = faiss.IndexFlatIP(dim)
        self._index.add(embeddings)
        self._anchor_ids = ids
        self._anchor_texts = texts

    # ------------------------------------------------------------------
    # Retrieval
    # ------------------------------------------------------------------

    def retrieve(self, event: Evidence, top_k: int = 20) -> List[RetrievalResult]:
        """Return the top_k anchors most similar to the event's raw_text."""
        if self._index is None or self._index.ntotal == 0:
            return []

        query_vec = self.embedding_model.encode([event.raw_text])
        query_vec = _l2_normalize(query_vec)

        k = min(top_k, self._index.ntotal)
        scores, indices = self._index.search(query_vec, k)

        results: list[RetrievalResult] = []
        for score, idx in zip(scores[0], indices[0]):
            if idx < 0:
                continue
            results.append(
                RetrievalResult(
                    anchor_id=self._anchor_ids[idx],
                    score=float(score),
                    source="dense",
                )
            )
        return results

    # ------------------------------------------------------------------
    # Persistence
    # ------------------------------------------------------------------

    def save_index(self, path: str | Path | None = None) -> None:
        """Persist Faiss index and anchor id mapping to disk."""
        save_path = Path(path) if path is not None else self._index_path
        if save_path is None:
            raise ValueError("no index_path configured and no path argument given")
        if self._index is None:
            return

        save_path.parent.mkdir(parents=True, exist_ok=True)
        faiss.write_index(self._index, str(save_path))

        meta_path = save_path.with_suffix(".ids")
        with meta_path.open("w", encoding="utf-8") as f:
            for anchor_id in self._anchor_ids:
                f.write(anchor_id + "\n")

    def _load_index(self) -> None:
        """Load a previously saved Faiss index and anchor id mapping."""
        if self._index_path is None or not self._index_path.exists():
            return

        self._index = faiss.read_index(str(self._index_path))
        meta_path = self._index_path.with_suffix(".ids")
        if meta_path.exists():
            with meta_path.open("r", encoding="utf-8") as f:
                self._anchor_ids = [line.strip() for line in f if line.strip()]


def _l2_normalize(vectors: np.ndarray) -> np.ndarray:
    """L2-normalize each row vector in-place and return it."""
    norms = np.linalg.norm(vectors, axis=1, keepdims=True)
    norms = np.maximum(norms, 1e-12)
    vectors /= norms
    return vectors
