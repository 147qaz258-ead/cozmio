"""SPLADE sparse neural retrieval for Wake Anchor ranking.

SparseRetriever uses SPLADE (SParse Lexical AnD Expansion) models to produce
sparse vector representations where each dimension corresponds to a vocabulary
term with a learned importance weight. Retrieval is performed via sparse dot
product between query and anchor vectors.

When the ``transformers`` library is unavailable, falls back to TF-IDF sparse
scoring via ``sklearn.feature_extraction.text.TfidfVectorizer``.

Sparse scores are retrieval scores used for ranking and fusion only.
They do NOT represent confidence or intervention-worthiness.
"""
from __future__ import annotations

import json
import logging
from dataclasses import dataclass
from pathlib import Path
from typing import List

import numpy as np

from latent_world_core.wake_anchor import Anchor
from latent_world_core.wake_evidence import Evidence

logger = logging.getLogger(__name__)

_TRANSFORMERS_AVAILABLE = True
try:
    from transformers import AutoModelForMaskedLM, AutoTokenizer
    import torch
except ImportError:
    _TRANSFORMERS_AVAILABLE = False


@dataclass(frozen=True)
class RetrievalResult:
    """A single retrieval hit from sparse retrieval."""

    anchor_id: str
    score: float
    source: str = "sparse"


class SparseRetriever:
    """Retrieves anchors relevant to an evidence event using SPLADE sparse
    neural representations.

    Null Anchor (id="NULL") is never indexed; it participates via the
    ranking layer, not retrieval.

    When ``transformers`` is not installed, the retriever transparently
    falls back to TF-IDF sparse scoring via scikit-learn.
    """

    def __init__(
        self,
        model_name: str = "naver/splade-cocondenser-ensembledistil",
        index_path: str | Path | None = None,
    ) -> None:
        self._model_name = model_name
        self._index_path = Path(index_path) if index_path is not None else None
        self._anchor_ids: list[str] = []
        self._anchor_texts: list[str] = []
        self._anchor_vectors: np.ndarray | None = None
        self._indexed = False
        self._use_splade = _TRANSFORMERS_AVAILABLE

        # SPLADE model components (lazy-loaded)
        self._tokenizer: object | None = None
        self._model: object | None = None

        # TF-IDF fallback components
        self._tfidf_vectorizer: object | None = None
        self._tfidf_matrix: object | None = None

        if self._index_path is not None and self._index_path.exists():
            self._load_index()

    # ------------------------------------------------------------------
    # Indexing
    # ------------------------------------------------------------------

    def index(self, anchors: list[Anchor]) -> None:
        """Index anchor texts into the sparse index.

        Null Anchors (id="NULL") are excluded from indexing.
        """
        filtered = [a for a in anchors if a.id != "NULL"]
        if not filtered:
            self._anchor_vectors = None
            self._anchor_ids = []
            self._anchor_texts = []
            self._indexed = True
            return

        self._anchor_ids = [a.id for a in filtered]
        self._anchor_texts = [a.text for a in filtered]

        if self._use_splade:
            self._ensure_splade_model()
            self._anchor_vectors = self._encode_splade(self._anchor_texts)
        else:
            self._anchor_vectors = self._build_tfidf_index(self._anchor_texts)

        self._indexed = True

        if self._index_path is not None:
            self._save_index()

    # ------------------------------------------------------------------
    # Retrieval
    # ------------------------------------------------------------------

    def retrieve(
        self,
        event: Evidence,
        top_k: int = 10,
    ) -> list[RetrievalResult]:
        """Retrieve top-k anchors relevant to the given evidence event.

        Returns RetrievalResult objects ordered by descending sparse score.
        """
        if not self._indexed or self._anchor_vectors is None or not self._anchor_ids:
            return []

        if self._use_splade:
            self._ensure_splade_model()
            query_vec = self._encode_splade([event.raw_text])
        else:
            query_vec = self._encode_tfidf_query(event.raw_text)

        # Sparse dot product: (1, V) @ (V, N) -> (1, N)
        scores = (query_vec @ self._anchor_vectors.T).flatten()

        k = min(top_k, len(self._anchor_ids))
        top_indices = np.argsort(scores)[::-1][:k]

        output: list[RetrievalResult] = []
        for idx in top_indices:
            score = float(scores[idx])
            if score <= 0:
                continue
            output.append(
                RetrievalResult(
                    anchor_id=self._anchor_ids[int(idx)],
                    score=score,
                    source="sparse",
                )
            )

        return output

    # ------------------------------------------------------------------
    # SPLADE encoding
    # ------------------------------------------------------------------

    def _ensure_splade_model(self) -> None:
        """Lazy-load SPLADE tokenizer and model."""
        if self._tokenizer is not None and self._model is not None:
            return
        if not _TRANSFORMERS_AVAILABLE:
            raise RuntimeError(
                "transformers library not available; cannot use SPLADE encoding"
            )
        logger.info("Loading SPLADE model: %s", self._model_name)
        self._tokenizer = AutoTokenizer.from_pretrained(self._model_name)
        self._model = AutoModelForMaskedLM.from_pretrained(self._model_name)
        self._model.eval()

    def _encode_splade(self, texts: list[str]) -> np.ndarray:
        """Encode texts into SPLADE sparse vectors.

        SPLADE computes: max over sequence positions of ReLU(log(1 + softmax(logits)))
        for each vocabulary token, producing a sparse vector in vocab space.
        """
        if self._tokenizer is None or self._model is None:
            raise RuntimeError("SPLADE model not loaded")

        all_vectors: list[np.ndarray] = []
        for text in texts:
            tokens = self._tokenizer(
                text, return_tensors="pt", padding=True, truncation=True, max_length=512
            )
            with torch.no_grad():
                output = self._model(**tokens)

            logits = output.logits  # (1, seq_len, vocab_size)
            # SPLADE aggregation: max over sequence dim of ReLU(log(1 + softmax))
            sparse_vec = torch.max(
                torch.relu(
                    torch.log1p(torch.softmax(logits, dim=-1))
                ),
                dim=1,
            ).values  # (1, vocab_size)

            all_vectors.append(sparse_vec.squeeze(0).numpy())

        return np.array(all_vectors)  # (N, vocab_size)

    # ------------------------------------------------------------------
    # TF-IDF fallback
    # ------------------------------------------------------------------

    def _build_tfidf_index(self, texts: list[str]) -> np.ndarray:
        """Build TF-IDF sparse matrix from anchor texts."""
        from sklearn.feature_extraction.text import TfidfVectorizer

        self._tfidf_vectorizer = TfidfVectorizer(
            norm="l2",
            sublinear_tf=True,
            max_features=50_000,
        )
        self._tfidf_matrix = self._tfidf_vectorizer.fit_transform(texts)
        return np.asarray(self._tfidf_matrix.todense())

    def _encode_tfidf_query(self, text: str) -> np.ndarray:
        """Encode a query text using the fitted TF-IDF vectorizer."""
        if self._tfidf_vectorizer is None:
            raise RuntimeError("TF-IDF vectorizer not fitted")
        vec = self._tfidf_vectorizer.transform([text])
        return np.asarray(vec.todense())

    # ------------------------------------------------------------------
    # Persistence
    # ------------------------------------------------------------------

    def _save_index(self) -> None:
        """Persist sparse index and metadata to disk."""
        if self._anchor_vectors is None or self._index_path is None:
            return

        self._index_path.mkdir(parents=True, exist_ok=True)

        # Save anchor vectors
        np.save(str(self._index_path / "sparse_vectors.npy"), self._anchor_vectors)

        # Save metadata
        meta = {
            "anchor_ids": self._anchor_ids,
            "anchor_texts": self._anchor_texts,
            "model_name": self._model_name,
            "use_splade": self._use_splade,
        }
        meta_path = self._index_path / "sparse_meta.json"
        meta_path.write_text(json.dumps(meta, ensure_ascii=False), encoding="utf-8")

        # Save TF-IDF vectorizer if used
        if not self._use_splade and self._tfidf_vectorizer is not None:
            import pickle

            vec_path = self._index_path / "tfidf_vectorizer.pkl"
            with vec_path.open("wb") as f:
                pickle.dump(self._tfidf_vectorizer, f)

    def _load_index(self) -> None:
        """Load a previously saved sparse index and metadata."""
        if self._index_path is None or not self._index_path.exists():
            return

        vec_path = self._index_path / "sparse_vectors.npy"
        meta_path = self._index_path / "sparse_meta.json"

        if not vec_path.exists() or not meta_path.exists():
            return

        self._anchor_vectors = np.load(str(vec_path))

        meta = json.loads(meta_path.read_text(encoding="utf-8"))
        self._anchor_ids = meta["anchor_ids"]
        self._anchor_texts = meta["anchor_texts"]
        self._model_name = meta.get("model_name", self._model_name)
        self._use_splade = meta.get("use_splade", self._use_splade)

        # Restore TF-IDF vectorizer if applicable
        if not self._use_splade:
            import pickle

            vec_pkl = self._index_path / "tfidf_vectorizer.pkl"
            if vec_pkl.exists():
                with vec_pkl.open("rb") as f:
                    self._tfidf_vectorizer = pickle.load(f)  # noqa: S301

        self._indexed = True
