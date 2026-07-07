from __future__ import annotations

import math
from typing import Any


FEATURE_SCHEMA_VERSION = "cozmio_worldbench_round2_candidate_feature_schema_v1"
HISTORY_WINDOW = 8
HASH_UNIT_WIDTH = 4


def _safe_float(value: Any, default: float = 0.0) -> float:
    try:
        if value is None:
            return default
        number = float(value)
    except (TypeError, ValueError):
        return default
    return number if math.isfinite(number) else default


def _safe_int(value: Any, default: int = 0) -> int:
    try:
        if value is None:
            return default
        return int(value)
    except (TypeError, ValueError):
        return default


def _scaled(value: Any, divisor: float) -> float:
    if divisor == 0:
        return 0.0
    return round(_safe_float(value) / divisor, 8)


def _state_values(record: dict[str, Any]) -> dict[str, float]:
    state = record.get("state_t")
    if not isinstance(state, dict):
        return {}
    values = state.get("values")
    if not isinstance(values, dict):
        return {}
    result: dict[str, float] = {}
    for key, value in values.items():
        number = _safe_float(value)
        result[str(key)] = round(number, 8)
    return result


def _hash_units(value: Any, *, width: int = HASH_UNIT_WIDTH) -> list[float]:
    text = str(value or "")
    if text.startswith("sha256:"):
        text = text[7:]
    units: list[float] = []
    for index in range(width):
        start = index * 2
        chunk = text[start : start + 2]
        try:
            units.append(round(int(chunk, 16) / 255.0, 8))
        except ValueError:
            units.append(0.0)
    while len(units) < width:
        units.append(0.0)
    return units


def _hash_distance(left: Any, right: Any, *, width: int = 16) -> float:
    left_text = str(left or "")
    right_text = str(right or "")
    if left_text.startswith("sha256:"):
        left_text = left_text[7:]
    if right_text.startswith("sha256:"):
        right_text = right_text[7:]
    if not left_text and not right_text:
        return 0.0
    compared = max(min(len(left_text), len(right_text), width), 1)
    diff = sum(1 for index in range(compared) if left_text[index : index + 1] != right_text[index : index + 1])
    return round(diff / compared, 8)


def _dict_delta(current: dict[str, float], previous: dict[str, float]) -> dict[str, float]:
    keys = sorted(set(current) | set(previous))
    return {key: round(current.get(key, 0.0) - previous.get(key, 0.0), 8) for key in keys}


def _dict_l1(values: dict[str, float]) -> float:
    return round(sum(abs(value) for value in values.values()), 8)


def _ocr_surface(record: dict[str, Any]) -> dict[str, Any]:
    obs = record.get("observation_t")
    obs = obs if isinstance(obs, dict) else {}
    ocr = obs.get("ocr_ref")
    ocr = ocr if isinstance(ocr, dict) else {}
    bbox = ocr.get("bbox_stats")
    bbox = bbox if isinstance(bbox, dict) else {}
    confidence = ocr.get("confidence_stats")
    confidence = confidence if isinstance(confidence, dict) else {}
    unicode_profile = ocr.get("unicode_profile")
    unicode_profile = unicode_profile if isinstance(unicode_profile, dict) else {}
    text_hash = ocr.get("text_hash")
    return {
        "line_count": _safe_int(ocr.get("line_count")),
        "char_count": _safe_int(ocr.get("char_count")),
        "symbol_ratio": round(_safe_float(ocr.get("symbol_ratio")), 8),
        "confidence_count": _safe_int(confidence.get("count")),
        "confidence_mean": round(_safe_float(confidence.get("mean")), 8),
        "confidence_min": round(_safe_float(confidence.get("min")), 8),
        "confidence_max": round(_safe_float(confidence.get("max")), 8),
        "bbox_count": _safe_int(bbox.get("count")),
        "bbox_area_sum_scaled": _scaled(bbox.get("area_sum"), 1_000_000.0),
        "bbox_width_scaled": _scaled(_safe_int(bbox.get("max_x")) - _safe_int(bbox.get("min_x")), 10_000.0),
        "bbox_height_scaled": _scaled(_safe_int(bbox.get("max_y")) - _safe_int(bbox.get("min_y")), 10_000.0),
        "unicode_letter_like": _safe_int(unicode_profile.get("Lu")) + _safe_int(unicode_profile.get("Ll")) + _safe_int(unicode_profile.get("Lo")),
        "unicode_number_like": _safe_int(unicode_profile.get("Nd")) + _safe_int(unicode_profile.get("Nl")),
        "unicode_symbol_like": _safe_int(unicode_profile.get("So")) + _safe_int(unicode_profile.get("Sm")) + _safe_int(unicode_profile.get("Sc")),
        "unicode_space_like": _safe_int(unicode_profile.get("Zs")) + _safe_int(unicode_profile.get("Zl")) + _safe_int(unicode_profile.get("Zp")),
        "text_hash_units": _hash_units(text_hash),
    }


def _visual_descriptor(record: dict[str, Any], previous_record: dict[str, Any] | None) -> dict[str, Any]:
    obs = record.get("observation_t")
    obs = obs if isinstance(obs, dict) else {}
    previous_obs = previous_record.get("observation_t") if isinstance(previous_record, dict) else {}
    previous_obs = previous_obs if isinstance(previous_obs, dict) else {}
    frame = obs.get("frame_ref")
    frame = frame if isinstance(frame, dict) else {}
    visual = obs.get("visual_ref")
    visual = visual if isinstance(visual, dict) else {}
    previous_frame = previous_obs.get("frame_ref")
    previous_frame = previous_frame if isinstance(previous_frame, dict) else {}
    current_hash = visual.get("visual_hash") or frame.get("visual_hash") or ""
    previous_hash = previous_frame.get("visual_hash") or ""
    current_ref = visual.get("visual_ref") or frame.get("visual_ref") or ""
    pixel = visual.get("pixel_descriptor")
    pixel = pixel if isinstance(pixel, dict) else {}
    mean_rgb = pixel.get("mean_rgb") if isinstance(pixel.get("mean_rgb"), list) else []
    std_rgb = pixel.get("std_rgb") if isinstance(pixel.get("std_rgb"), list) else []
    brightness_bucket = str(pixel.get("brightness_bucket") or "unknown")
    brightness_codes = {"dark": 0.25, "mid": 0.5, "bright": 0.75}
    width = _safe_int(pixel.get("width"))
    height = _safe_int(pixel.get("height"))
    return {
        "visual_present": 1.0 if current_ref else 0.0,
        "visual_evidence_present": 1.0 if visual.get("visual_evidence_present") else 0.0,
        "file_size_mb": _scaled(frame.get("file_size_bytes"), 1_000_000.0),
        "frame_offset_s": _scaled(frame.get("offset_ms"), 1_000.0),
        "visual_hash_units": _hash_units(current_hash),
        "visual_hash_changed_from_previous": 1.0 if current_hash and previous_hash and current_hash != previous_hash else 0.0,
        "visual_hash_prefix_distance": _hash_distance(previous_hash, current_hash),
        "pixel_descriptor_present": 1.0 if pixel.get("descriptor_status") == "computed" else 0.0,
        "pixel_width_scaled": _scaled(width, 10_000.0),
        "pixel_height_scaled": _scaled(height, 10_000.0),
        "pixel_aspect_ratio": round(width / height, 8) if height > 0 else 0.0,
        "pixel_mean_r": _scaled(mean_rgb[0] if len(mean_rgb) > 0 else 0.0, 255.0),
        "pixel_mean_g": _scaled(mean_rgb[1] if len(mean_rgb) > 1 else 0.0, 255.0),
        "pixel_mean_b": _scaled(mean_rgb[2] if len(mean_rgb) > 2 else 0.0, 255.0),
        "pixel_std_r": _scaled(std_rgb[0] if len(std_rgb) > 0 else 0.0, 255.0),
        "pixel_std_g": _scaled(std_rgb[1] if len(std_rgb) > 1 else 0.0, 255.0),
        "pixel_std_b": _scaled(std_rgb[2] if len(std_rgb) > 2 else 0.0, 255.0),
        "pixel_edge_density": round(_safe_float(pixel.get("edge_density")), 8),
        "pixel_brightness_code": brightness_codes.get(brightness_bucket, 0.0),
    }


def _window_surface(record: dict[str, Any], previous_record: dict[str, Any] | None) -> dict[str, Any]:
    obs = record.get("observation_t")
    obs = obs if isinstance(obs, dict) else {}
    previous_obs = previous_record.get("observation_t") if isinstance(previous_record, dict) else {}
    previous_obs = previous_obs if isinstance(previous_obs, dict) else {}
    window = obs.get("window_ref")
    window = window if isinstance(window, dict) else {}
    previous_window = previous_obs.get("window_ref")
    previous_window = previous_window if isinstance(previous_window, dict) else {}
    rect = window.get("screen_rect") if isinstance(window.get("screen_rect"), list) else []
    width = _safe_int(rect[2] if len(rect) > 2 else 0)
    height = _safe_int(rect[3] if len(rect) > 3 else 0)
    title_hash = window.get("window_title_hash")
    previous_title_hash = previous_window.get("window_title_hash") or window.get("previous_window_title_hash")
    process_name = str(window.get("process_name") or "")
    previous_process = str(previous_window.get("process_name") or window.get("previous_process_name") or "")
    return {
        "title_length": _safe_int(window.get("window_title_length")),
        "title_hash_units": _hash_units(title_hash),
        "title_hash_changed_from_previous": 1.0 if title_hash and previous_title_hash and title_hash != previous_title_hash else 0.0,
        "process_changed_from_previous": 1.0 if process_name and previous_process and process_name != previous_process else 0.0,
        "screen_area_scaled": round(max(width, 0) * max(height, 0) / 4_000_000.0, 8),
    }


def _history_entry(record: dict[str, Any], previous_record: dict[str, Any] | None) -> dict[str, Any]:
    current_state = _state_values(record)
    previous_state = _state_values(previous_record) if isinstance(previous_record, dict) else {}
    delta = _dict_delta(current_state, previous_state)
    strata = record.get("mechanical_strata")
    strata = strata if isinstance(strata, dict) else {}
    return {
        "sequence_index": _safe_int(record.get("sequence_index")),
        "timestamp_gap_ms": _safe_int(record.get("timestamp_gap_ms")),
        "timestamp_gap_s": _scaled(record.get("timestamp_gap_ms"), 1_000.0),
        "state_values": current_state,
        "state_delta_from_previous": delta,
        "state_delta_l1_from_previous": _dict_l1(delta),
        "ocr_surface": _ocr_surface(record),
        "visual_descriptor": _visual_descriptor(record, previous_record),
        "window_surface": _window_surface(record, previous_record),
        "strata_flags": {str(key): 1.0 if value == "yes" else 0.0 for key, value in sorted(strata.items())},
    }


def candidate_feature_manifest() -> dict[str, Any]:
    return {
        "schema_version": FEATURE_SCHEMA_VERSION,
        "history_window": HISTORY_WINDOW,
        "groups": ["history_t", "mechanical_deltas_t", "ocr_surface_t", "visual_descriptor_t"],
        "raw_text_included": False,
        "gold_fields_included": False,
        "image_pixels_loaded": True,
        "visual_source": "observation_t.visual_ref.pixel_descriptor_low_cost_pillow",
    }


def build_candidate_input_features(record: dict[str, Any], history_records: list[dict[str, Any]] | None = None) -> dict[str, Any]:
    history = list(history_records or [record])
    if not history or history[-1].get("transition_id") != record.get("transition_id"):
        history.append(record)
    history = history[-HISTORY_WINDOW:]
    entries: list[dict[str, Any]] = []
    for index, item in enumerate(history):
        previous = history[index - 1] if index > 0 else None
        entries.append(_history_entry(item, previous))
    current_state = _state_values(record)
    previous_state = _state_values(history[-2]) if len(history) > 1 else {}
    older_state = _state_values(history[0]) if len(history) > 1 else {}
    previous_delta = _dict_delta(current_state, previous_state)
    window_delta = _dict_delta(current_state, older_state)
    return {
        "feature_schema_ref": candidate_feature_manifest(),
        "history_t": entries,
        "mechanical_deltas_t": {
            "history_count": len(entries),
            "previous_available": 1.0 if len(history) > 1 else 0.0,
            "state_delta_from_previous": previous_delta,
            "state_delta_l1_from_previous": _dict_l1(previous_delta),
            "state_delta_from_history_start": window_delta,
            "state_delta_l1_from_history_start": _dict_l1(window_delta),
            "timestamp_gap_delta_from_previous_ms": _safe_int(record.get("timestamp_gap_ms")) - _safe_int(history[-2].get("timestamp_gap_ms")) if len(history) > 1 else 0,
        },
        "ocr_surface_t": _ocr_surface(record),
        "visual_descriptor_t": _visual_descriptor(record, history[-2] if len(history) > 1 else None),
    }
