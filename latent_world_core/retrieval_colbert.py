"""ColBERT late-interaction retrieval for Wake Anchor ranking.

ColBERTRetriever encodes each token of every anchor into its own embedding
vector (unlike dense retrieval which collapses the whole document into one
vector).  Retrieval uses the MaxSim late-interaction scoring:

    score(Q, D) = sum_i  max_j  cosine_similarity(q_i, d_j)

where q_i are query token embeddings and d_j are document token embeddings.
This allows fine-grained token-level matching that captures lexical nuance
better than single-vector dense approaches.

When the ``transformers`` library is unavailable, the retriever falls back
to a simple token-overlap scoring (bag-of-words cosine similarity).

ColBERT scores are retrieval scores used for ranking and fusion only.
They do NOT represent confidence or intervention-worthiness.
"""
from __future__ import annotations

import json
import logging
import re
from dataclasses import dataclass
from pathlib import Path
from typing import List

import numpy as np

from latent_world_core.wake_anchor import Anchor
from latent_world_core.wake_evidence import Evidence

logger = logging.getLogger(__name__)

_TRANSFORMERS_AVAILABLE = True
try:
    from transformers import AutoModel, AutoTokenizer
    import torch
except ImportError:
    _TRANSFORMERS_AVAILABLE = False

# Simple tokeniser for fallback overlap scoring
_TOKEN_RE = re.compile(r"[\w]+")


@dataclass(frozen=True)
class RetrievalResult:
    """A single retrieval hit from ColBERT late-interaction retrieval."""

    anchor_id: str
    score: float
    source: str = "colbert"


class ColBERTRetriever:
    """Retrieves anchors relevant to an evidence event using ColBERT
    late-interaction MaxSim scoring.

    Null Anchor (id="NULL") is never indexed; it participates via the
    ranking layer, not retrieval.

    When ``transformers`` is not installed, the retriever transparently
    falls back to token-overlap scoring (bag-of-words cosine similarity).
    """

    def __init__(
        self,
        model_name: str = "colbert-ir/colbertv2.0",
        index_path: str | Path | None = None,
    ) -> None:
        self._model_name = model_name
        self._index_path = Path(index_path) if index_path is not None else None
        self._anchor_ids: list[str] = []
        self._anchor_texts: list[str] = []
        # Per-anchor token embedding matrices: list of (num_tokens, dim) arrays
        self._doc_embeddings: list[np.ndarray] | None = None
        self._indexed = False
        self._use_colbert = _TRANSFORMERS_AVAILABLE

        # ColBERT model components (lazy-loaded)
        self._tokenizer: object | None = None
        self._model: object | None = None

        # Fallback token-overlap components
        self._fallback_vocab: dict[str, int] | None = None
        self._fallback_doc_vectors: np.ndarray | None = None

        if self._index_path is not None and self._index_path.exists():
            self._load_index()

    # ------------------------------------------------------------------
    # Indexing
    # ------------------------------------------------------------------

    def index(self, anchors: list[Anchor]) -> None:
        """Index anchor texts into the ColBERT index.

        Null Anchors (id="NULL") are excluded from indexing.
        """
        filtered = [a for a in anchors if a.id != "NULL"]
        if not filtered:
            self._doc_embeddings = None
            self._anchor_ids = []
            self._anchor_texts = []
            self._fallback_doc_vectors = None
            self._fallback_vocab = None
            self._indexed = True
            return

        self._anchor_ids = [a.id for a in filtered]
        self._anchor_texts = [a.text for a in filtered]

        if self._use_colbert:
            self._ensure_colbert_model()
            self._doc_embeddings = self._encode_documents(self._anchor_texts)
        else:
            self._build_fallback_index(self._anchor_texts)

        self._indexed = True

        if self._index_path is not None:
            self._save_index()

    # ------------------------------------------------------------------
    # Retrieval
    # ------------------------------------------------------------------

    def retrieve(
        self,
        event: Evidence,
        context=None,  # noqa: ARG002 — kept for API parity with other retrievers
        top_k: int = 10,
    ) -> list[RetrievalResult]:
        """Retrieve top-k anchors relevant to the given evidence event.

        Returns RetrievalResult objects ordered by descending MaxSim score.
        """
        if not self._indexed or not self._anchor_ids:
            return []

        if self._use_colbert and self._doc_embeddings is not None:
            return self._retrieve_colbert(event.raw_text, top_k)

        return self._retrieve_fallback(event.raw_text, top_k)

    # ------------------------------------------------------------------
    # ColBERT encoding and scoring
    # ------------------------------------------------------------------

    def _ensure_colbert_model(self) -> None:
        """Lazy-load ColBERT tokenizer and model."""
        if self._tokenizer is not None and self._model is not None:
            return
        if not _TRANSFORMERS_AVAILABLE:
            raise RuntimeError(
                "transformers library not available; cannot use ColBERT encoding"
            )
        logger.info("Loading ColBERT model: %s", self._model_name)
        self._tokenizer = AutoTokenizer.from_pretrained(self._model_name)
        self._model = AutoModel.from_pretrained(self._model_name)
        self._model.eval()

    def _encode_query(self, text: str) -> np.ndarray:
        """Encode a query into per-token embeddings.

        Returns array of shape (num_query_tokens, dim).
        """
        if self._tokenizer is None or self._model is None:
            raise RuntimeError("ColBERT model not loaded")

        tokens = self._tokenizer(
            text, return_tensors="pt", padding=True, truncation=True, max_length=512
        )
        with torch.no_grad():
            output = self._model(**tokens)

        # last_hidden_state: (1, seq_len, dim) -> (seq_len, dim)
        embeddings = output.last_hidden_state.squeeze(0).numpy()

        # L2-normalise each token embedding for cosine similarity
        norms = np.linalg.norm(embeddings, axis=1, keepdims=True)
        norms = np.maximum(norms, 1e-9)
        embeddings = embeddings / norms

        return embeddings

    def _encode_documents(self, texts: list[str]) -> list[np.ndarray]:
        """Encode document texts into per-token embeddings.

        Returns list of arrays, each of shape (num_doc_tokens, dim).
        """
        if self._tokenizer is None or self._model is None:
            raise RuntimeError("ColBERT model not loaded")

        all_embeddings: list[np.ndarray] = []
        for text in texts:
            tokens = self._tokenizer(
                text, return_tensors="pt", padding=True, truncation=True, max_length=512
            )
            with torch.no_grad():
                output = self._model(**tokens)

            # (1, seq_len, dim) -> (seq_len, dim)
            emb = output.last_hidden_state.squeeze(0).numpy()

            # L2-normalise each token embedding
            norms = np.linalg.norm(emb, axis=1, keepdims=True)
            norms = np.maximum(norms, 1e-9)
            emb = emb / norms

            all_embeddings.append(emb)

        return all_embeddings

    @staticmethod
    def _maxsim_score(query_emb: np.ndarray, doc_emb: np.ndarray) -> float:
        """Compute ColBERT MaxSim score between query and document.

        For each query token, find the max cosine similarity with any
        document token, then sum across query tokens.

        Args:
            query_emb: shape (num_query_tokens, dim), L2-normalised
            doc_emb: shape (num_doc_tokens, dim), L2-normalised

        Returns:
            MaxSim score (float).
        """
        # Cosine similarity matrix: (num_q, num_d)
        sim_matrix = query_emb @ doc_emb.T
        # For each query token, take the max similarity over doc tokens
        max_sims = np.max(sim_matrix, axis=1)
        # Sum across query tokens
        return float(np.sum(max_sims))

    def _retrieve_colbert(
        self, query_text: str, top_k: int
    ) -> list[RetrievalResult]:
        """Retrieve using ColBERT MaxSim late interaction."""
        query_emb = self._encode_query(query_text)

        scores: list[tuple[int, float]] = []
        for idx, doc_emb in enumerate(self._doc_embeddings):
            score = self._maxsim_score(query_emb, doc_emb)
            scores.append((idx, score))

        # Sort descending by score
        scores.sort(key=lambda x: x[1], reverse=True)

        k = min(top_k, len(scores))
        output: list[RetrievalResult] = []
        for idx, score in scores[:k]:
            output.append(
                RetrievalResult(
                    anchor_id=self._anchor_ids[idx],
                    score=score,
                    source="colbert",
                )
            )

        return output

    # ------------------------------------------------------------------
    # Token-overlap fallback
    # ------------------------------------------------------------------

    def _tokenize(self, text: str) -> list[str]:
        """Lowercase word tokenization matching the BM25 tokeniser pattern."""
        return _TOKEN_RE.findall(text.lower())

    def _build_fallback_index(self, texts: list[str]) -> None:
        """Build a bag-of-words index for token-overlap fallback scoring."""
        # Build vocabulary from all anchor texts
        vocab: dict[str, int] = {}
        for text in texts:
            for tok in self._tokenize(text):
                if tok not in vocab:
                    vocab[tok] = len(vocab)

        self._fallback_vocab = vocab

        # Build document vectors (TF with L2 normalisation)
        doc_vectors = np.zeros((len(texts), len(vocab)), dtype=np.float64)
        for i, text in enumerate(texts):
            tokens = self._tokenize(text)
            for tok in tokens:
                if tok in vocab:
                    doc_vectors[i, vocab[tok]] += 1.0

        # L2-normalise rows
        norms = np.linalg.norm(doc_vectors, axis=1, keepdims=True)
        norms = np.maximum(norms, 1e-9)
        doc_vectors = doc_vectors / norms

        self._fallback_doc_vectors = doc_vectors

    def _encode_fallback_query(self, text: str) -> np.ndarray:
        """Encode a query into a bag-of-words vector using the fallback vocab."""
        if self._fallback_vocab is None:
            raise RuntimeError("Fallback vocabulary not built")

        vec = np.zeros(len(self._fallback_vocab), dtype=np.float64)
        tokens = self._tokenize(text)
        for tok in tokens:
            if tok in self._fallback_vocab:
                vec[self._fallback_vocab[tok]] += 1.0

        norm = np.linalg.norm(vec)
        if norm > 0:
            vec = vec / norm

        return vec

    def _retrieve_fallback(
        self, query_text: str, top_k: int
    ) -> list[RetrievalResult]:
        """Retrieve using token-overlap cosine similarity (fallback)."""
        if self._fallback_doc_vectors is None:
            return []

        query_vec = self._encode_fallback_query(query_text)

        # Cosine similarity (both vectors L2-normalised, so dot = cosine)
        scores = (self._fallback_doc_vectors @ query_vec).flatten()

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
                    source="colbert",
                )
            )

        return output

    # ------------------------------------------------------------------
    # Persistence
    # ------------------------------------------------------------------

    def _save_index(self) -> None:
        """Persist ColBERT index and metadata to disk."""
        if self._index_path is None:
            return

        self._index_path.mkdir(parents=True, exist_ok=True)

        # Save metadata
        meta = {
            "anchor_ids": self._anchor_ids,
            "anchor_texts": self._anchor_texts,
            "model_name": self._model_name,
            "use_colbert": self._use_colbert,
            "num_docs": len(self._anchor_ids),
        }
        if self._use_colbert and self._doc_embeddings is not None:
            # Save each document's token embedding matrix
            meta["doc_shapes"] = [list(emb.shape) for emb in self._doc_embeddings]
            # Concatenate all embeddings into one array for efficient storage
            all_embs = np.concatenate(self._doc_embeddings, axis=0)
            np.save(str(self._index_path / "colbert_embeddings.npy"), all_embs)
        elif not self._use_colbert:
            # Save fallback components
            if self._fallback_doc_vectors is not None:
                np.save(
                    str(self._index_path / "colbert_fallback_vectors.npy"),
                    self._fallback_doc_vectors,
                )
            if self._fallback_vocab is not None:
                vocab_meta = self._index_path / "colbert_fallback_vocab.json"
                vocab_meta.write_text(
                    json.dumps(self._fallback_vocab, ensure_ascii=False),
                    encoding="utf-8",
                )

        meta_path = self._index_path / "colbert_meta.json"
        meta_path.write_text(json.dumps(meta, ensure_ascii=False), encoding="utf-8")

    def _load_index(self) -> None:
        """Load a previously saved ColBERT index and metadata."""
        if self._index_path is None or not self._index_path.exists():
            return

        meta_path = self._index_path / "colbert_meta.json"
        if not meta_path.exists():
            return

        meta = json.loads(meta_path.read_text(encoding="utf-8"))
        self._anchor_ids = meta["anchor_ids"]
        self._anchor_texts = meta["anchor_texts"]
        self._model_name = meta.get("model_name", self._model_name)
        self._use_colbert = meta.get("use_colbert", self._use_colbert)

        if self._use_colbert:
            emb_path = self._index_path / "colbert_embeddings.npy"
            if not emb_path.exists():
                return
            all_embs = np.load(str(emb_path))
            # Reconstruct per-document embedding matrices from shapes
            doc_shapes = meta.get("doc_shapes", [])
            if doc_shapes:
                offset = 0
                self._doc_embeddings = []
                for shape in doc_shapes:
                    num_tokens = shape[0]
                    self._doc_embeddings.append(all_embs[offset : offset + num_tokens])
                    offset += num_tokens
            else:
                # Fallback: treat entire array as single document
                self._doc_embeddings = [all_embs]
        else:
            # Load fallback components
            vec_path = self._index_path / "colbert_fallback_vectors.npy"
            vocab_path = self._index_path / "colbert_fallback_vocab.json"
            if vec_path.exists():
                self._fallback_doc_vectors = np.load(str(vec_path))
            if vocab_path.exists():
                self._fallback_vocab = json.loads(
                    vocab_path.read_text(encoding="utf-8")
                )

        self._indexed = True
