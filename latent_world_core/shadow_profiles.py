from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path


RAW_OCR_MAINLINE = "raw-ocr-mainline"
WAKE_ARENA_REPLAY = "wake-arena-replay"


@dataclass(frozen=True)
class ShadowSourceConfig:
    source_kind: str
    evidence_path: Path
    samples_path: Path | None
    anchor_registry_path: Path | None
    replay_samples_allowed: bool


def resolve_shadow_source(
    *,
    profile: str | None,
    data_mode: str,
    evidence_path: Path,
    output_dir: Path,
    samples_path: Path | None,
    anchor_registry_path: Path | None,
) -> ShadowSourceConfig:
    """Resolve mechanical source policy for shadow mode."""
    if profile != "mainline":
        if data_mode == WAKE_ARENA_REPLAY:
            if samples_path is None:
                raise ValueError("wake-arena-replay requires --samples")
            return ShadowSourceConfig(
                source_kind="wake_arena_replay",
                evidence_path=evidence_path,
                samples_path=samples_path,
                anchor_registry_path=None,
                replay_samples_allowed=True,
            )
        if samples_path is not None:
            raise ValueError("Wake Arena samples require --data-mode wake-arena-replay")
        return ShadowSourceConfig(
            source_kind="demo",
            evidence_path=evidence_path,
            samples_path=None,
            anchor_registry_path=anchor_registry_path,
            replay_samples_allowed=False,
        )

    if data_mode == RAW_OCR_MAINLINE:
        if samples_path is not None:
            raise ValueError("raw OCR mainline must not load Wake Arena samples")
        _require_existing_evidence(evidence_path)
        return ShadowSourceConfig(
            source_kind="raw_ocr_export",
            evidence_path=evidence_path,
            samples_path=None,
            anchor_registry_path=anchor_registry_path,
            replay_samples_allowed=False,
        )

    if data_mode == WAKE_ARENA_REPLAY:
        if samples_path is None:
            raise ValueError("wake-arena-replay requires --samples")
        return ShadowSourceConfig(
            source_kind="wake_arena_replay",
            evidence_path=evidence_path,
            samples_path=samples_path,
            anchor_registry_path=None,
            replay_samples_allowed=True,
        )

    raise ValueError(f"unknown shadow data mode: {data_mode}")


def _require_existing_evidence(evidence_path: Path) -> None:
    if not evidence_path.exists():
        raise FileNotFoundError(f"raw OCR evidence not found: {evidence_path}")
    if evidence_path.stat().st_size == 0:
        raise ValueError(f"raw OCR evidence is empty: {evidence_path}")
