# Runtime World Truth Report

Generated: 2026-06-04T20:47:32.3065914+08:00

## Summary

- Pass: False
- screen_memory.db: 151150592 bytes
- current.md: 759843 bytes, fn=project_current_md, ocr_blocks=0
- day.md: 4238703 bytes, fn=project_day_md, ocr_blocks=0
- projector lag: 29244ms

## Checks

- [PASS] screen_memory_db_exists: Size: 151150592 bytes
- [PASS] current_md_exists: Size: 759843 bytes
- [FAIL] current_md_size_budget: Size 759843 vs budget 65536
- [FAIL] current_md_uses_index_projection: projection_fn: project_current_md
- [PASS] current_md_zero_fenced_ocr: fenced ocr blocks: 0
- [FAIL] current_md_has_frame_refs: screen_memory:frame refs found: False
- [PASS] day_md_exists: Size: 4238703 bytes
- [FAIL] day_md_size_budget: Size 4238703 vs budget 262144
- [FAIL] day_md_uses_index_projection: projection_fn: project_day_md
- [PASS] day_md_zero_fenced_ocr: fenced ocr blocks: 0
- [FAIL] day_md_has_range_refs: screen_memory:range refs found: False
- [PASS] projector_lag_acceptable: Lag: 29244ms
- [PASS] projector_health_json_readable: last_tick_ms: 1780577224350
