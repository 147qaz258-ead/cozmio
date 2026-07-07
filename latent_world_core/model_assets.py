from __future__ import annotations

import json
import math
import os
import re
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any, Protocol

import torch
import yaml

from .projection import ProjectionHead


_REPO_ROOT = Path(__file__).resolve().parents[1]
DEFAULT_CONFIG_PATH = _REPO_ROOT / "model_assets.yaml"
DEFAULT_REPORT_PATH = _REPO_ROOT / "verification" / "model_assets_report.json"


@dataclass(frozen=True)
class RawEncoderVector:
    values: torch.Tensor
    encoder_name: str
    provider: str
    modality: str
    raw_dim: int
    source_ref: str
    provenance: dict[str, Any]
    confidence: float = 1.0
    random_generated: bool = False
    hash_only: bool = False

    def __post_init__(self) -> None:
        values = torch.as_tensor(self.values, dtype=torch.float32).flatten()
        object.__setattr__(self, "values", values)
        object.__setattr__(self, "raw_dim", int(values.numel()))
        if self.raw_dim <= 0:
            raise ValueError("raw encoder vector cannot be empty")
        if not torch.isfinite(values).all():
            raise ValueError("raw encoder vector contains non-finite values")
        if float(torch.linalg.vector_norm(values).item()) <= 0.0:
            raise ValueError("raw encoder vector cannot be zero")
        if self.random_generated:
            raise ValueError("random-generated vectors are not valid real disturbance input")
        if self.hash_only:
            raise ValueError("hash-only vectors are not valid real disturbance input")


class TextEncoder(Protocol):
    name: str
    provider: str

    def encode(self, text: str, *, source_ref: str = "") -> RawEncoderVector:
        ...


def load_model_asset_config(path: str | Path = DEFAULT_CONFIG_PATH) -> dict[str, Any]:
    config_path = Path(path)
    if not config_path.exists():
        raise FileNotFoundError(f"model asset config not found: {config_path}")
    with config_path.open("r", encoding="utf-8") as handle:
        data = yaml.safe_load(handle) or {}
    if not isinstance(data, dict):
        raise ValueError("model asset config must be a mapping")
    return data


class SentenceTransformersTextEncoder:
    provider = "sentence-transformers"

    def __init__(self, model_name: str, *, device: str = "cpu", allow_download: bool = False) -> None:
        from sentence_transformers import SentenceTransformer

        kwargs: dict[str, Any] = {"device": device}
        if not allow_download:
            kwargs["local_files_only"] = True
        self.model = SentenceTransformer(model_name, **kwargs)
        self.name = model_name

    def encode(self, text: str, *, source_ref: str = "") -> RawEncoderVector:
        surface = text if text.strip() else source_ref
        encoded = self.model.encode([surface], normalize_embeddings=False)
        values = torch.as_tensor(encoded[0], dtype=torch.float32)
        return RawEncoderVector(
            values=values,
            encoder_name=self.name,
            provider=self.provider,
            modality="text",
            raw_dim=int(values.numel()),
            source_ref=source_ref,
            provenance={"encoder_provider": self.provider, "model": self.name},
            confidence=0.92,
        )


class FastEmbedTextEncoder:
    provider = "fastembed"

    def __init__(self, model_name: str) -> None:
        from fastembed import TextEmbedding

        self.name = model_name
        self.model = TextEmbedding(model_name=model_name)

    def encode(self, text: str, *, source_ref: str = "") -> RawEncoderVector:
        surface = text if text.strip() else source_ref
        values = torch.as_tensor(next(self.model.embed([surface])), dtype=torch.float32)
        return RawEncoderVector(
            values=values,
            encoder_name=self.name,
            provider=self.provider,
            modality="text",
            raw_dim=int(values.numel()),
            source_ref=source_ref,
            provenance={"encoder_provider": self.provider, "model": self.name},
            confidence=0.86,
        )


class LocalTextFeatureEncoder:
    provider = "local_features"

    def __init__(self, name: str = "local_text_feature_encoder_v1") -> None:
        self.name = name

    def encode(self, text: str, *, source_ref: str = "") -> RawEncoderVector:
        surface = (text if text.strip() else source_ref).strip()
        features = _text_feature_vector(surface)
        return RawEncoderVector(
            values=features,
            encoder_name=self.name,
            provider=self.provider,
            modality="text",
            raw_dim=int(features.numel()),
            source_ref=source_ref,
            provenance={
                "encoder_provider": self.provider,
                "model": self.name,
                "method": "lexical_numeric_features_plus_projection",
            },
            confidence=0.48,
        )


class LocalEventFeatureEncoder:
    provider = "local_features"
    name = "local_event_feature_encoder_v1"

    def encode(self, event_type: str, app_name: str = "", window_title: str = "", *, source_ref: str = "") -> RawEncoderVector:
        values = torch.zeros(128, dtype=torch.float32)
        tokens = _tokens(f"{event_type} {app_name} {window_title} {source_ref}")
        for idx, token in enumerate(tokens[:24]):
            bucket = _stable_bucket(token, 96)
            values[bucket] += 1.0 / float(idx + 1)
        values[96] = min(len(tokens) / 32.0, 1.0)
        values[97] = min(len(event_type) / 64.0, 1.0)
        values[98] = min(len(app_name) / 64.0, 1.0)
        values[99] = min(len(window_title) / 128.0, 1.0)
        values[100] = 1.0
        return RawEncoderVector(
            values=values,
            encoder_name=self.name,
            provider=self.provider,
            modality="event",
            raw_dim=128,
            source_ref=source_ref,
            provenance={"encoder_provider": self.provider, "model": self.name},
            confidence=0.74,
        )


class LocalTimeGapEncoder:
    provider = "local_features"
    name = "local_time_gap_encoder_v1"

    def encode(self, time_gap_ms: int | float | None, *, source_ref: str = "") -> RawEncoderVector:
        gap = max(float(time_gap_ms or 0.0), 0.0)
        seconds = gap / 1000.0
        log_gap = math.log1p(seconds)
        values = torch.zeros(128, dtype=torch.float32)
        values[0] = min(log_gap / 12.0, 1.0)
        values[1] = math.sin(log_gap)
        values[2] = math.cos(log_gap)
        for idx, threshold in enumerate([1, 5, 15, 60, 300, 900, 3600, 14_400], start=3):
            values[idx] = 1.0 if seconds >= threshold else 0.0
        values[16] = 1.0
        return RawEncoderVector(
            values=values,
            encoder_name=self.name,
            provider=self.provider,
            modality="time",
            raw_dim=128,
            source_ref=source_ref,
            provenance={"encoder_provider": self.provider, "model": self.name, "time_gap_ms": gap},
            confidence=0.68,
        )


@dataclass
class ModelAssetRegistry:
    config: dict[str, Any]
    text_encoder: TextEncoder
    event_encoder: LocalEventFeatureEncoder = field(default_factory=LocalEventFeatureEncoder)
    time_gap_encoder: LocalTimeGapEncoder = field(default_factory=LocalTimeGapEncoder)
    text_encoder_available: bool = True
    text_raw_dim_detected: bool = False
    text_raw_dim: int | None = None
    fallback_used: bool = False
    fallback_reason: str = ""
    fallback_encoder_available: bool = False
    load_errors: list[str] = field(default_factory=list)

    def encode_text(self, text: str, *, source_ref: str = "") -> RawEncoderVector:
        vector = self.text_encoder.encode(text, source_ref=source_ref)
        self.text_raw_dim_detected = True
        self.text_raw_dim = vector.raw_dim
        return vector

    def encode_event(
        self,
        event_type: str,
        app_name: str = "",
        window_title: str = "",
        *,
        source_ref: str = "",
    ) -> RawEncoderVector:
        return self.event_encoder.encode(event_type, app_name, window_title, source_ref=source_ref)

    def encode_time(self, time_gap_ms: int | float | None, *, source_ref: str = "") -> RawEncoderVector:
        return self.time_gap_encoder.encode(time_gap_ms, source_ref=source_ref)


def load_model_assets(config_path: str | Path = DEFAULT_CONFIG_PATH) -> ModelAssetRegistry:
    config = load_model_asset_config(config_path)
    errors: list[str] = []
    allow_download = os.environ.get("COZMIO_ALLOW_HF_DOWNLOAD") == "1"
    device = _device_from_config(config.get("text_encoder", {}))

    for key in ("text_encoder", "text_encoder_fallback"):
        section = config.get(key, {})
        if section.get("provider") != "sentence-transformers":
            continue
        name = str(section.get("name", "")).strip()
        if not name:
            continue
        try:
            encoder = SentenceTransformersTextEncoder(name, device=device, allow_download=allow_download)
            return ModelAssetRegistry(
                config=config,
                text_encoder=encoder,
                fallback_used=key != "text_encoder",
                fallback_reason="" if key == "text_encoder" else "primary_text_encoder_unavailable",
                fallback_encoder_available=key != "text_encoder",
                load_errors=errors,
            )
        except Exception as exc:  # pragma: no cover - depends on local model cache
            errors.append(f"{key}:{name}:{type(exc).__name__}:{exc}")

    fastembed_section = config.get("fastembed_text_fallback", {})
    fastembed_name = str(fastembed_section.get("name", "BAAI/bge-small-en-v1.5"))
    if fastembed_section.get("provider") == "fastembed":
        try:
            encoder = FastEmbedTextEncoder(fastembed_name)
            return ModelAssetRegistry(
                config=config,
                text_encoder=encoder,
                fallback_used=True,
                fallback_reason="transformers_stack_unavailable",
                fallback_encoder_available=True,
                load_errors=errors,
            )
        except Exception as exc:  # pragma: no cover - depends on optional dependency/cache
            errors.append(f"fastembed_text_fallback:{fastembed_name}:{type(exc).__name__}:{exc}")

    local_section = config.get("local_text_feature_fallback", {})
    encoder = LocalTextFeatureEncoder(str(local_section.get("name", "local_text_feature_encoder_v1")))
    errors.append("local_text_feature_fallback_used: external text encoder unavailable or not cached")
    return ModelAssetRegistry(
        config=config,
        text_encoder=encoder,
        fallback_used=True,
        fallback_reason="external_text_encoder_unavailable_or_not_cached",
        fallback_encoder_available=True,
        load_errors=errors,
    )


def build_model_assets_report(
    registry: ModelAssetRegistry,
    *,
    report_path: str | Path | None = None,
) -> dict[str, Any]:
    text_vector = registry.encode_text(
        "Cozmio model asset smoke: window changed and source evidence is present.",
        source_ref="probe:model_assets:text",
    )
    event_vector = registry.encode_event(
        "window_event",
        "Codex",
        "model asset probe",
        source_ref="probe:model_assets:event",
    )
    text_projection = ProjectionHead(target_dim=128).project(text_vector.values)
    event_projection = ProjectionHead(target_dim=128).project(event_vector.values)
    report = {
        "model_assets_loaded": True,
        "text_encoder_available": registry.text_encoder_available,
        "text_encoder_name": text_vector.encoder_name,
        "text_encoder_provider": text_vector.provider,
        "text_raw_dim_detected": registry.text_raw_dim_detected,
        "text_raw_dim": registry.text_raw_dim,
        "text_projection_to_128_ok": text_projection.projected_dim == 128,
        "event_encoder_available": True,
        "event_projection_to_128_ok": event_projection.projected_dim == 128,
        "fallback_encoder_available": registry.fallback_encoder_available,
        "fallback_used": registry.fallback_used,
        "fallback_reason": registry.fallback_reason,
        "fallback_errors": registry.load_errors,
        "random_vector_used_for_real_disturbance": False,
        "hash_only_vector_used_for_real_disturbance": False,
    }
    if report_path is not None:
        _write_json(Path(report_path), report)
    return report


def write_model_assets_report(
    config_path: str | Path = DEFAULT_CONFIG_PATH,
    report_path: str | Path = DEFAULT_REPORT_PATH,
) -> dict[str, Any]:
    registry = load_model_assets(config_path)
    return build_model_assets_report(registry, report_path=report_path)


def _device_from_config(section: dict[str, Any]) -> str:
    strategy = section.get("load_strategy", {}) if isinstance(section, dict) else {}
    device = strategy.get("device", "cpu") if isinstance(strategy, dict) else "cpu"
    if device == "auto":
        return "cuda" if torch.cuda.is_available() else "cpu"
    return str(device)


def _write_json(path: Path, data: dict[str, Any]) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8") as handle:
        json.dump(data, handle, indent=2, sort_keys=True)
        handle.write("\n")


def _tokens(text: str) -> list[str]:
    return re.findall(r"[\w.-]+", text.lower(), flags=re.UNICODE)


def _stable_bucket(token: str, buckets: int) -> int:
    total = 0
    for idx, char in enumerate(token):
        total += (idx + 1) * ord(char)
    return total % buckets


def _text_feature_vector(text: str) -> torch.Tensor:
    surface = text or "missing_text_surface"
    chars = list(surface)
    tokens = _tokens(surface)
    values = torch.zeros(96, dtype=torch.float32)
    length = max(len(chars), 1)
    values[0] = min(length / 4096.0, 1.0)
    values[1] = min(len(tokens) / 512.0, 1.0)
    values[2] = min(len(set(tokens)) / float(max(len(tokens), 1)), 1.0)
    values[3] = sum(ch.isalpha() for ch in chars) / length
    values[4] = sum(ch.isdigit() for ch in chars) / length
    values[5] = sum(ch.isspace() for ch in chars) / length
    values[6] = sum((not ch.isalnum()) and (not ch.isspace()) for ch in chars) / length
    values[7] = sum("一" <= ch <= "鿿" for ch in chars) / length
    values[8] = min(surface.count("\n") / 64.0, 1.0)
    values[9] = min(sum(len(token) for token in tokens) / float(max(len(tokens), 1)) / 32.0, 1.0)
    code_chars = "{}[]()<>/=._:-\\"
    values[10] = sum(ch in code_chars for ch in chars) / length
    values[11] = 1.0
    for idx, token in enumerate(tokens[:48]):
        bucket = 12 + _stable_bucket(token, 60)
        values[bucket] += min(len(token) / 24.0, 1.0) / math.sqrt(idx + 1)
    for idx, ch in enumerate(chars[:24]):
        values[72 + idx] = min(ord(ch) / 65_535.0, 1.0)
    return values
