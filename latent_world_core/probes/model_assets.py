from __future__ import annotations

from latent_world_core.model_assets import DEFAULT_REPORT_PATH, write_model_assets_report


def main() -> None:
    report = write_model_assets_report(report_path=DEFAULT_REPORT_PATH)
    for key in [
        "model_assets_loaded",
        "text_encoder_available",
        "text_raw_dim_detected",
        "text_raw_dim",
        "text_projection_to_128_ok",
        "event_encoder_available",
        "event_projection_to_128_ok",
        "fallback_encoder_available",
        "fallback_used",
        "fallback_reason",
        "random_vector_used_for_real_disturbance",
        "hash_only_vector_used_for_real_disturbance",
    ]:
        value = report.get(key)
        text = str(value).lower() if isinstance(value, bool) else str(value)
        print(f"{key}={text}")

    required = [
        "model_assets_loaded",
        "text_encoder_available",
        "text_raw_dim_detected",
        "text_projection_to_128_ok",
        "event_encoder_available",
        "event_projection_to_128_ok",
    ]
    failed = [key for key in required if not report.get(key)]
    if report.get("random_vector_used_for_real_disturbance") is not False:
        failed.append("random_vector_used_for_real_disturbance")
    if report.get("hash_only_vector_used_for_real_disturbance") is not False:
        failed.append("hash_only_vector_used_for_real_disturbance")
    if failed:
        raise SystemExit(f"model_assets_failed={','.join(failed)}")


if __name__ == "__main__":
    main()
