from __future__ import annotations

import hashlib
import json
import math
import re
import unicodedata
from collections import Counter
from pathlib import Path
from typing import Any, Iterable, Mapping


HASH_PREFIX = "sha256:"
STATE_FEATURES = (
    "time_of_day",
    "timestamp_gap",
    "ocr_line_count",
    "ocr_char_count",
    "ocr_symbol_ratio",
    "ocr_confidence_mean",
    "bbox_coverage",
    "window_hash_value",
    "process_hash_value",
    "window_changed",
    "segment_changed",
    "visual_present",
    "visual_size",
    "visual_content_hash",
    "visual_mean_r",
    "visual_mean_g",
    "visual_mean_b",
    "visual_std_r",
    "visual_std_g",
    "visual_std_b",
    "visual_edge_density",
    "visual_q00_r",
    "visual_q00_g",
    "visual_q00_b",
    "visual_q01_r",
    "visual_q01_g",
    "visual_q01_b",
    "visual_q10_r",
    "visual_q10_g",
    "visual_q10_b",
    "visual_q11_r",
    "visual_q11_g",
    "visual_q11_b",
    "frame_offset",
    "source_kind_value",
    "sequence_position",
)


def normalize_for_json(value: Any) -> Any:
    if isinstance(value, Mapping):
        return {str(key): normalize_for_json(value[key]) for key in sorted(value)}
    if isinstance(value, (list, tuple)):
        return [normalize_for_json(item) for item in value]
    if isinstance(value, float):
        if not math.isfinite(value):
            raise ValueError("non-finite float is not canonical")
        rounded = round(value, 8)
        return 0.0 if rounded == 0.0 else rounded
    if isinstance(value, (str, int, bool)) or value is None:
        return value
    return str(value)


def canonical_json_bytes(value: Any) -> bytes:
    return json.dumps(
        normalize_for_json(value),
        ensure_ascii=False,
        sort_keys=True,
        separators=(",", ":"),
    ).encode("utf-8")


def sha256_bytes(data: bytes) -> str:
    return f"{HASH_PREFIX}{hashlib.sha256(data).hexdigest()}"


def sha256_json(value: Any) -> str:
    return sha256_bytes(canonical_json_bytes(value))


def file_sha256(path: Path, max_bytes: int | None = None) -> str:
    digest = hashlib.sha256()
    remaining = max_bytes
    with path.open("rb") as handle:
        while True:
            size = 1024 * 1024
            if remaining is not None:
                if remaining <= 0:
                    break
                size = min(size, remaining)
            chunk = handle.read(size)
            if not chunk:
                break
            digest.update(chunk)
            if remaining is not None:
                remaining -= len(chunk)
    return f"{HASH_PREFIX}{digest.hexdigest()}"


def stable_unit_float(value: str) -> float:
    digest = hashlib.sha256(value.encode("utf-8", errors="replace")).digest()
    number = int.from_bytes(digest[:8], "big")
    return round(number / float(2**64 - 1), 8)


def bounded_preview_ref(text: str) -> dict[str, Any]:
    return {
        "char_count": len(text),
        "text_hash": sha256_bytes(text.encode("utf-8", errors="replace")),
        "preview_char_limit": 0,
        "preview": "",
    }


def text_length_bucket(text: str) -> str:
    length = len(text)
    if length == 0:
        return "len_0"
    if length == 1:
        return "len_1"
    if length <= 8:
        return "len_2_8"
    if length <= 32:
        return "len_9_32"
    if length <= 128:
        return "len_33_128"
    if length <= 512:
        return "len_129_512"
    return "len_gt_512"


def symbol_ratio(text: str) -> float:
    if not text:
        return 0.0
    symbolic = 0
    for char in text:
        category = unicodedata.category(char)
        if category.startswith(("P", "S", "Z")):
            symbolic += 1
    return round(symbolic / len(text), 8)


def blank_or_symbol_bucket(text: str) -> str:
    if text == "":
        return "blank_text"
    ratio = symbol_ratio(text)
    if ratio >= 0.90:
        return "mostly_symbolic"
    if len(text.strip()) <= 1:
        return "one_visible_unit"
    return "mixed_or_textual"


def unicode_profile(text: str) -> dict[str, int]:
    counts: Counter[str] = Counter()
    for char in text:
        counts[unicodedata.category(char)] += 1
    return dict(sorted(counts.items()))


def timestamp_gap_bucket(gap_ms: int | None) -> str:
    if gap_ms is None:
        return "unknown_gap"
    if gap_ms <= 0:
        return "zero_or_negative"
    if gap_ms < 1_000:
        return "lt_1s"
    if gap_ms < 10_000:
        return "1s_10s"
    if gap_ms < 60_000:
        return "10s_60s"
    if gap_ms < 300_000:
        return "1m_5m"
    return "gte_5m"


def sequence_position_bucket(index: int, total: int) -> str:
    if total <= 1:
        return "only"
    ratio = index / max(total - 1, 1)
    if ratio < 0.10:
        return "first_decile"
    if ratio < 0.50:
        return "early_middle"
    if ratio < 0.90:
        return "late_middle"
    return "last_decile"


def text_delta_bucket(previous_hash: str | None, current_hash: str, previous_length: int, current_length: int) -> str:
    if previous_hash is None:
        return "first_record"
    if previous_hash == current_hash:
        return "same_text_hash"
    delta = abs(current_length - previous_length)
    if delta == 0:
        return "hash_changed_same_length"
    if delta <= 16:
        return "small_length_delta"
    if delta <= 128:
        return "medium_length_delta"
    return "large_length_delta"


def relation_bucket(previous_value: str | None, current_value: str | None) -> str:
    previous = previous_value or ""
    current = current_value or ""
    if not previous and not current:
        return "both_missing"
    if previous == current:
        return "same"
    if not previous:
        return "from_missing"
    if not current:
        return "to_missing"
    return "changed"


def numeric_bucket(value: float, cuts: Iterable[tuple[float, str]], default: str) -> str:
    for limit, name in cuts:
        if value <= limit:
            return name
    return default


def visual_change_bucket(previous_hash: str | None, current_hash: str | None) -> str:
    if not previous_hash and not current_hash:
        return "no_visual_ref"
    if not previous_hash:
        return "visual_ref_appeared"
    if not current_hash:
        return "visual_ref_missing_after_present"
    if previous_hash == current_hash:
        return "same_visual_hash"
    return "visual_hash_changed"


def safe_int(value: Any, default: int = 0) -> int:
    try:
        if value is None:
            return default
        return int(value)
    except (TypeError, ValueError):
        return default


def safe_float(value: Any, default: float = 0.0) -> float:
    try:
        if value is None:
            return default
        number = float(value)
    except (TypeError, ValueError):
        return default
    if not math.isfinite(number):
        return default
    return number


def normalize_path_ref(path: Path, root: Path) -> str:
    try:
        return path.resolve().relative_to(root.resolve()).as_posix()
    except ValueError:
        return path.as_posix()


def infer_visual_path(data_root: Path, video_path: str, storage_kind: str, offset_ms: int) -> Path | None:
    base = data_root / "screen_memory" / "videos" / video_path
    if storage_kind == "jpeg_sequence":
        index = max(int(offset_ms // 1000) + 1, 1)
        for suffix in (".jpg", ".jpeg", ".png"):
            candidate = base / f"{index:06d}{suffix}"
            if candidate.exists():
                return candidate
        return None
    if video_path:
        candidate = base
        if candidate.exists() and candidate.is_file():
            return candidate
    return None


def path_fingerprint(path_ref: str) -> str:
    return sha256_json({"path_ref": path_ref})


def image_sequence_ref(video_path: str, offset_ms: int) -> str:
    index = max(int(offset_ms // 1000) + 1, 1)
    cleaned = re.sub(r"\\+", "/", video_path).strip("/")
    return f"screen_memory/videos/{cleaned}/{index:06d}.jpg" if cleaned else ""


def canonical_state_features(observation: Mapping[str, Any], previous: Mapping[str, Any] | None, index: int, total: int) -> dict[str, float]:
    frame = observation.get("frame_ref", {})
    window = observation.get("window_ref", {})
    ocr = observation.get("ocr_ref", {})
    visual = observation.get("visual_ref", {})
    pixel = visual.get("pixel_descriptor") if isinstance(visual, Mapping) else {}
    pixel = pixel if isinstance(pixel, Mapping) else {}
    pixel_ok = str(pixel.get("descriptor_status")) == "computed"
    mean_rgb = pixel.get("mean_rgb") if pixel_ok and isinstance(pixel.get("mean_rgb"), list) else []
    std_rgb = pixel.get("std_rgb") if pixel_ok and isinstance(pixel.get("std_rgb"), list) else []
    qm = pixel.get("quadrant_mean_rgb") if pixel_ok and isinstance(pixel.get("quadrant_mean_rgb"), list) else []
    previous_frame = previous.get("frame_ref", {}) if previous else {}
    previous_window = previous.get("window_ref", {}) if previous else {}
    timestamp_ms = safe_int(frame.get("timestamp_ms"))
    previous_timestamp_ms = safe_int(previous_frame.get("timestamp_ms"), timestamp_ms)
    gap_ms = max(timestamp_ms - previous_timestamp_ms, 0)
    bbox = ocr.get("bbox_stats", {}) if isinstance(ocr, Mapping) else {}
    rect = window.get("screen_rect", []) if isinstance(window, Mapping) else []
    screen_area = 0
    if isinstance(rect, list) and len(rect) == 4:
        screen_area = max(safe_int(rect[2]) * safe_int(rect[3]), 0)
    bbox_area = safe_float(bbox.get("area_sum")) if isinstance(bbox, Mapping) else 0.0
    source_kind = str(frame.get("storage_kind", ""))
    features = {
        "time_of_day": round((timestamp_ms % 86_400_000) / 86_400_000.0, 8),
        "timestamp_gap": round(min(gap_ms, 300_000) / 300_000.0, 8),
        "ocr_line_count": round(min(safe_int(ocr.get("line_count")), 200) / 200.0, 8),
        "ocr_char_count": round(min(safe_int(ocr.get("char_count")), 5000) / 5000.0, 8),
        "ocr_symbol_ratio": safe_float(ocr.get("symbol_ratio")),
        "ocr_confidence_mean": safe_float(ocr.get("confidence_stats", {}).get("mean")) if isinstance(ocr.get("confidence_stats"), Mapping) else 0.0,
        "bbox_coverage": round(min(bbox_area / screen_area, 1.0), 8) if screen_area else 0.0,
        "window_hash_value": stable_unit_float(str(window.get("window_title_hash", ""))),
        "process_hash_value": stable_unit_float(str(window.get("process_name", ""))),
        "window_changed": 0.0 if window.get("window_event_id") == previous_window.get("window_event_id") else 1.0,
        "segment_changed": 0.0 if frame.get("segment_id") == previous_frame.get("segment_id") else 1.0,
        "visual_present": 1.0 if visual.get("visual_ref") else 0.0,
        "visual_size": round(min(safe_int(visual.get("file_size_bytes")), 10_000_000) / 10_000_000.0, 8),
        "visual_content_hash": stable_unit_float(str(visual.get("visual_hash") or frame.get("visual_hash") or "")),
        "visual_mean_r": round(min(safe_float(mean_rgb[0] if len(mean_rgb) > 0 else 0.0), 255.0) / 255.0, 8),
        "visual_mean_g": round(min(safe_float(mean_rgb[1] if len(mean_rgb) > 1 else 0.0), 255.0) / 255.0, 8),
        "visual_mean_b": round(min(safe_float(mean_rgb[2] if len(mean_rgb) > 2 else 0.0), 255.0) / 255.0, 8),
        "visual_std_r": round(min(safe_float(std_rgb[0] if len(std_rgb) > 0 else 0.0), 128.0) / 128.0, 8),
        "visual_std_g": round(min(safe_float(std_rgb[1] if len(std_rgb) > 1 else 0.0), 128.0) / 128.0, 8),
        "visual_std_b": round(min(safe_float(std_rgb[2] if len(std_rgb) > 2 else 0.0), 128.0) / 128.0, 8),
        "visual_edge_density": safe_float(pixel.get("edge_density")) if pixel_ok else 0.0,
        "visual_q00_r": round(min(safe_float(qm[0] if len(qm) > 0 else 0.0), 255.0) / 255.0, 8),
        "visual_q00_g": round(min(safe_float(qm[1] if len(qm) > 1 else 0.0), 255.0) / 255.0, 8),
        "visual_q00_b": round(min(safe_float(qm[2] if len(qm) > 2 else 0.0), 255.0) / 255.0, 8),
        "visual_q01_r": round(min(safe_float(qm[3] if len(qm) > 3 else 0.0), 255.0) / 255.0, 8),
        "visual_q01_g": round(min(safe_float(qm[4] if len(qm) > 4 else 0.0), 255.0) / 255.0, 8),
        "visual_q01_b": round(min(safe_float(qm[5] if len(qm) > 5 else 0.0), 255.0) / 255.0, 8),
        "visual_q10_r": round(min(safe_float(qm[6] if len(qm) > 6 else 0.0), 255.0) / 255.0, 8),
        "visual_q10_g": round(min(safe_float(qm[7] if len(qm) > 7 else 0.0), 255.0) / 255.0, 8),
        "visual_q10_b": round(min(safe_float(qm[8] if len(qm) > 8 else 0.0), 255.0) / 255.0, 8),
        "visual_q11_r": round(min(safe_float(qm[9] if len(qm) > 9 else 0.0), 255.0) / 255.0, 8),
        "visual_q11_g": round(min(safe_float(qm[10] if len(qm) > 10 else 0.0), 255.0) / 255.0, 8),
        "visual_q11_b": round(min(safe_float(qm[11] if len(qm) > 11 else 0.0), 255.0) / 255.0, 8),
        "frame_offset": round(min(safe_int(frame.get("offset_ms")), 300_000) / 300_000.0, 8),
        "source_kind_value": stable_unit_float(source_kind),
        "sequence_position": round(index / max(total - 1, 1), 8) if total > 1 else 0.0,
    }
    return {key: float(features[key]) for key in STATE_FEATURES}


def canonical_state_ref(observation: Mapping[str, Any], previous: Mapping[str, Any] | None, index: int, total: int) -> dict[str, Any]:
    features = canonical_state_features(observation, previous, index, total)
    state_hash = sha256_json({"state_features": features, "features": list(STATE_FEATURES)})
    return {
        "schema_version": "cozmio_round1_canonical_state_v2",
        "projection": "mechanical_observation_state_v2",
        "features": list(STATE_FEATURES),
        "values": features,
        "state_hash": state_hash,
    }


def state_delta(previous_state: Mapping[str, Any], current_state: Mapping[str, Any]) -> float:
    previous_values = previous_state.get("values", {})
    current_values = current_state.get("values", {})
    if not isinstance(previous_values, Mapping) or not isinstance(current_values, Mapping):
        return 0.0
    total = 0.0
    for key in STATE_FEATURES:
        total += abs(safe_float(current_values.get(key)) - safe_float(previous_values.get(key)))
    return round(total / len(STATE_FEATURES), 8)
