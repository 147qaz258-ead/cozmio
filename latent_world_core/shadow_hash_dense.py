from __future__ import annotations

from dataclasses import dataclass

from latent_world_core.wake_evidence import Evidence


@dataclass(frozen=True)
class HashDenseResult:
    anchor_id: str
    score: float
    source: str = "dense"


class HashDenseRetriever:
    """Small dense retriever for deterministic replay without faiss/OpenMP."""

    def __init__(self, embedding_model: object) -> None:
        self._embedding_model = embedding_model
        self._anchor_ids: list[str] = []
        self._anchor_texts: list[str] = []
        self._anchor_vectors = None

    def index(self, anchors: list[object]) -> None:
        filtered = [anchor for anchor in anchors if getattr(anchor, "id", None) != "NULL"]
        self._anchor_ids = [str(anchor.id) for anchor in filtered]
        self._anchor_texts = [str(anchor.text) for anchor in filtered]
        if self._anchor_texts:
            self._anchor_vectors = self._embedding_model.encode(self._anchor_texts)
        else:
            self._anchor_vectors = None

    def retrieve(self, event: Evidence, top_k: int = 20) -> list[HashDenseResult]:
        if self._anchor_vectors is None or not self._anchor_ids:
            return []
        query = self._embedding_model.encode([event.raw_text])[0]
        scores = self._anchor_vectors @ query
        order = sorted(range(len(self._anchor_ids)), key=lambda idx: float(scores[idx]), reverse=True)
        return [
            HashDenseResult(anchor_id=self._anchor_ids[idx], score=float(scores[idx]))
            for idx in order[:top_k]
        ]
