# Data Contracts

Data contracts define the schema boundary between the Rust/Tauri runtime and the Python latent-world layer.

## Boundary

The data contract boundary exists **only** between Rust and Python. Each side owns its internal storage and does not directly access the other's:

- Rust/Tauri owns SQLite, in-memory state, and the Tauri event bus.
- Python owns its own models, vector stores, and inference state.

Communication happens exclusively through JSONL files with schemas defined here.

## Write Direction

| File | Writer | Reader | Format |
|------|--------|--------|--------|
| `evidence_events.jsonl` | Rust/Tauri | Python | One JSON object per line, conforming to `evidence_event.json` |
| `wake_decisions.jsonl` | Python | Rust/Tauri | One JSON object per line, conforming to `wake_decision.json` |

**No cross-penetration**: Python does not read Tauri's SQLite. Rust does not call Python functions. The JSONL files are the sole interface.

## Schema Versioning

Each record includes a `schema_version` field (string, e.g. `"1"`). This is separate from the JSON Schema `$schema` field.

- **Major version bump** (e.g. `"1"` to `"2"`): removing a required field, changing a field type, or narrowing an enum. Readers must reject records with an unrecognized major version.
- **Minor changes** (within the same major version): adding optional fields, widening an enum, relaxing constraints. Readers must tolerate unknown fields (`additionalProperties: true`).

## Extension Rules

1. **New optional fields** may be added without breaking readers. Writers should not assume readers will use them.
2. **New enum values** may be added to existing string enums. Readers must handle unknown enum values gracefully (e.g. treat as `"unknown"` or skip).
3. **New `kind` values** in evidence events follow the same rule: readers must not crash on unrecognized kinds.
4. **Removing or renaming a field** requires a major schema version bump.
5. **Changing a field type** requires a major schema version bump.

## Schema Files

- `evidence_event.json` — Evidence Event JSON Schema (Rust writes, Python reads)
- `wake_decision.json` — WakeDecision JSON Schema (Python writes, Rust reads)
