from __future__ import annotations

import hashlib
from typing import List

import numpy as np


class EmbeddingModel:
    """Wrapper around SentenceTransformersTextEncoder with fallback to hash encoding.

    Tries to load the specified SentenceTransformer model.  If that fails
    (model not cached, library missing, etc.), falls back to a deterministic
    hash-based encoding so that the rest of the retrieval pipeline can still
    be exercised in tests and offline environments.
    """

    def __init__(self, model_name: str = "BAAI/bge-small-zh-v1.5", force_fallback: bool = False) -> None:
        self.model_name = model_name
        self._encoder = None
        self._dim: int | None = None
        self._fallback = False

        if force_fallback:
            self._encoder = None
            self._fallback = True
            self._dim = 128
            return

        # Try SentenceTransformersTextEncoder from model_assets first
        try:
            from latent_world_core.model_assets import SentenceTransformersTextEncoder

            self._encoder = SentenceTransformersTextEncoder(
                model_name, device="cpu", allow_download=False
            )
            # Probe dimension with a short string
            probe = self._encoder.encode("probe", source_ref="dim_probe")
            self._dim = probe.raw_dim
            return
        except Exception:
            pass

        # Try raw sentence_transformers package directly
        try:
            from sentence_transformers import SentenceTransformer

            self._encoder = _SentenceTransformerShim(model_name)
            probe_vec = self._encoder.encode(["probe"])
            self._dim = probe_vec.shape[1]
            return
        except Exception:
            pass

        # Fallback: deterministic hash encoding
        self._encoder = None
        self._fallback = True
        self._dim = 128  # fixed hash dimension

    @property
    def dim(self) -> int:
        assert self._dim is not None
        return self._dim

    @property
    def is_fallback(self) -> bool:
        return self._fallback

    def encode(self, texts: List[str]) -> np.ndarray:
        """Batch encode a list of strings.  Returns (N, dim) float32 array."""
        if self._fallback:
            return np.stack([self._hash_encode(t) for t in texts]).astype(np.float32)

        if isinstance(self._encoder, _SentenceTransformerShim):
            return self._encoder.encode(texts)

        # SentenceTransformersTextEncoder — encode one at a time, stack
        vectors = []
        for text in texts:
            raw = self._encoder.encode(text, source_ref="embedding_batch")
            vectors.append(raw.values.numpy())
        return np.stack(vectors).astype(np.float32)

    def encode_single(self, text: str) -> np.ndarray:
        """Encode a single string.  Returns (dim,) float32 array."""
        return self.encode([text])[0]

    # ------------------------------------------------------------------
    # Deterministic hash fallback
    # ------------------------------------------------------------------

    def _hash_encode(self, text: str) -> np.ndarray:
        """Produce a deterministic 128-dim vector from text via SHA-256."""
        vec = np.zeros(self._dim, dtype=np.float32)
        tokens = _simple_tokenize(text)
        for idx, token in enumerate(tokens[:64]):
            h = hashlib.sha256(token.encode("utf-8")).digest()
            # Use 4 bytes per bucket index, 4 bytes for the value
            bucket = int.from_bytes(h[:4], "little") % self._dim
            value = int.from_bytes(h[4:8], "little") / (2**32)
            vec[bucket] += value / (idx + 1)
        # L2-normalize so cosine similarity works via inner product
        norm = np.linalg.norm(vec)
        if norm > 0:
            vec /= norm
        return vec


class _SentenceTransformerShim:
    """Thin shim so we can call .encode(texts) -> ndarray directly."""

    def __init__(self, model_name: str) -> None:
        from sentence_transformers import SentenceTransformer

        self.model = SentenceTransformer(model_name)

    def encode(self, texts: List[str]) -> np.ndarray:
        return self.model.encode(texts, normalize_embeddings=False).astype(np.float32)


def _simple_tokenize(text: str) -> list[str]:
    import re

    return re.findall(r"[\w.-]+", text.lower(), flags=re.UNICODE)
