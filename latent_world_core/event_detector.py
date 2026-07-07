"""EventDetector — converts raw signal stream into deduplicated ActivitySignal events."""
from __future__ import annotations

import logging
import re
import uuid
from typing import Any

from latent_world_core.signals import ActivitySignal

logger = logging.getLogger(__name__)

_REQUIRED_FIELDS = ("app_name", "window_title", "text", "timestamp")

_TOKEN_SPLIT = re.compile(r"[\s\p{P}]+") if False else re.compile(r"[\s.,;:!?\-_()\[\]{}<>\"'`/\\@#$%^&*+=|~]+")


def _tokenize(text: str) -> set[str]:
    """Split text into a set of lowercase tokens on whitespace/punctuation."""
    return {tok.lower() for tok in _TOKEN_SPLIT.split(text) if tok}


def _jaccard(a: set[str], b: set[str]) -> float:
    """Jaccard similarity between two token sets."""
    if not a and not b:
        return 1.0
    if not a or not b:
        return 0.0
    return len(a & b) / len(a | b)


class EventDetector:
    """Detects independent events from a stream of raw signals.

    Rules:
    - Window switch (app_name or window_title change) → new event.
    - Text Jaccard similarity > 0.9 with previous event → merge (return None).
    - Otherwise → new event.
    """

    _SIMILARITY_THRESHOLD = 0.9

    def __init__(self) -> None:
        self._prev_app: str | None = None
        self._prev_title: str | None = None
        self._prev_tokens: set[str] = set()

    def detect(self, raw_signal: dict[str, Any]) -> ActivitySignal | None:
        """Process a raw signal dict and return an ActivitySignal if it's a new event.

        Raises:
            ValueError: If required fields are missing from raw_signal.
        """
        # --- validate required fields ---
        missing = [f for f in _REQUIRED_FIELDS if f not in raw_signal]
        if missing:
            raise ValueError(f"raw_signal missing required fields: {missing}")

        app_name: str = raw_signal["app_name"]
        window_title: str = raw_signal["window_title"]
        text: str = raw_signal.get("text") or raw_signal.get("ocr_text", "")

        # --- window switch detection ---
        window_changed = (
            self._prev_app is not None
            and (app_name != self._prev_app or window_title != self._prev_title)
        )

        # --- text dedup via Jaccard ---
        cur_tokens = _tokenize(text)
        is_first = self._prev_app is None
        text_similar = (
            not is_first
            and not window_changed
            and _jaccard(cur_tokens, self._prev_tokens) > self._SIMILARITY_THRESHOLD
        )

        if text_similar:
            # merge — not a new event
            return None

        # --- emit new event ---
        self._prev_app = app_name
        self._prev_title = window_title
        self._prev_tokens = cur_tokens

        return self._build_signal(raw_signal)

    @staticmethod
    def _build_signal(raw: dict[str, Any]) -> ActivitySignal:
        """Build an ActivitySignal, auto-generating missing optional/id fields."""
        signal_id = raw.get("signal_id") or f"evt-{uuid.uuid4().hex[:12]}"
        timestamp = raw["timestamp"]
        source_type = raw.get("source_type", "screen_ocr")
        source_ref = raw.get("source_ref", f"event_detector:{signal_id}")

        return ActivitySignal(
            signal_id=signal_id,
            timestamp=timestamp,
            source_type=source_type,
            source_ref=source_ref,
            text=raw.get("text", ""),
            image_ref=raw.get("image_ref"),
            event_type=raw.get("event_type", "unknown"),
            app_name=raw.get("app_name", ""),
            window_title=raw.get("window_title", ""),
            time_gap_ms=raw.get("time_gap_ms"),
            metadata=raw.get("metadata") or {},
        )
