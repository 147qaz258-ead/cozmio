# WorldCore Predictive Candidate Round 1

This package is a lab-only Worldbench lane for building a real AppData-backed
transition dataset and evaluator input surface.

Boundary:

- It reads local Cozmio evidence roots such as `screen_memory`, `fact_stream`,
  `sessions`, `traces`, and `world`.
- It writes artifacts under `verification/worldbench/predictive_round1/`.
- It does not import, route, or modify Recall, Curator, desktop actions,
  memory writes, proactive behavior, or the Tauri main loop.
- Records are retained even when OCR text is empty, symbolic, duplicated, or the
  only available evidence is a visual reference.
- If a CLI cap such as `--max-transitions` is used, the cap is recorded as
  `run_limit` in output manifests and reports.

Worker A owns the data front door for Round 1:

- `inventory.py`: source inventory and projection freshness.
- `schema.py`: explicit dataclasses and validation helpers.
- `canonical.py`: deterministic hashes, mechanical feature extraction, and
  canonical state sketches.
- `dataset.py`: transition dataset builder.
- `visual_sidecar.py`: image sidecar descriptors.
- `strata.py`: mechanical strata reports.
- `splits.py`: chronological segment-aware split assignment.

This package is research infrastructure. Its artifacts can support later
candidate scoring, but they are not a WorldCore promotion and they do not
change product runtime behavior.
