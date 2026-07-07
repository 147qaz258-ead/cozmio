# errors/ Directory Format

## Directory Structure

```
errors/
├── summary.json
├── ocr/
│   └── engine_failures.jsonl
├── curator/
│   └── abstains.jsonl
├── memory/
│   └── write_failures.jsonl
├── capture/
│   └── capture_errors.jsonl
└── world/
    └── aggregation_failure.jsonl
```

Each module gets its own subdirectory. Each error type is a separate `.jsonl` file.

## JSONL Format

Each line is a self-contained JSON object with the following fields:

### Required Fields

| Field | Type | Description |
|-------|------|-------------|
| `timestamp` | string | RFC 3339 timestamp (e.g. `"2026-06-23T12:34:56.789Z"`) |
| `module` | string | Module name (e.g. `"ocr"`, `"curator"`, `"memory"`, `"capture"`, `"world"`) |
| `error_type` | string | Error type (e.g. `"engine_failures"`, `"abstains"`, `"write_failures"`) |
| `severity` | string | Severity level: `"error"`, `"warn"`, `"info"` |
| `payload` | object | Additional structured data about the error |

### Optional Fields (inside `payload`)

| Field | Type | Description |
|-------|------|-------------|
| `stack_trace` | string | Stack trace if available |
| `context` | object | Additional context key-value pairs |
| `retry_count` | integer | Number of retries attempted |
| `message` | string | Human-readable error description |

### Example Line

```json
{"timestamp":"2026-06-23T12:34:56.789Z","module":"ocr","error_type":"engine_failures","severity":"error","payload":{"message":"PaddleOCR process exited with code 1","retry_count":2,"context":{"frame_id":"abc123","engine":"paddle"}}}
```

## Rotation Rule

When a single `.jsonl` file exceeds 10 MB, it is rotated:

- `engine_failures.jsonl` -> `engine_failures.jsonl.1`
- `engine_failures.jsonl.1` -> `engine_failures.jsonl.2`
- ...up to `.jsonl.5`. The oldest (`.jsonl.5`) is deleted.

After rotation, the current `.jsonl` file starts fresh.

## Recording Interface

```rust
error_recorder::record_error(base_dir, module, error_type, entry)
```

- `base_dir`: application data directory
- `module`: module name (determines subdirectory)
- `error_type`: error type (determines filename)
- `entry`: `ErrorEntry` struct with all fields

## Summary

Call `error_recorder::generate_summary(base_dir)` to scan all `.jsonl` files and produce `errors/summary.json`:

```json
{
  "total_entries": 42,
  "by_module": { "ocr": 30, "curator": 12 },
  "by_severity": { "error": 35, "warn": 7 }
}
```

Unparseable lines are counted in `total_entries` but omitted from module/severity breakdowns.
