# Recall Admission Eval

This directory is the RP-8 scaffold for measuring recall admission quality.

The current 50-case dataset is `fixture_scaffold`, not a real product-quality
claim. It verifies the evaluator shape, metric math, trace completeness checks,
route-health checks, abstention checks, and the 98% gate.

The runner must not report a 98% pass until at least 50 cases have
`label_origin = "runtime_human_labeled"`.

Current required categories:

- `normal_useful`: 20 cases
- `amendment_overrides_history`: 10 cases
- `should_abstain_no_recall`: 10 cases
- `rejected_superseded`: 5 cases
- `multi_source_material`: 5 cases

Run:

```powershell
powershell -ExecutionPolicy Bypass -File .\verification\recall_admission_eval\run_recall_admission_eval.ps1
```

Expected scaffold status:

```text
needs_real_runtime_cases
```

That status means the evaluator and fixture gate are healthy, but real
human-labeled runtime traces are still missing.
