# Decision Gate: When to Optimize OCR Algorithm

Date: 2026-06-02

## Context

Cozmio uses OCR as its foundational layer for screen memory. However, OCR latency or accuracy is often subjectively reported as "poor." We must establish a mechanical threshold for when OCR optimization (algorithm tuning, parameter changes, backend swapping) is permitted, to prevent endless tweaking of models without measuring the actual impact on the agent's memory pipeline.

## Decision Rules

Before any OCR algorithm or parameter optimization can begin, you must run the OCR information retention evaluation:

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File verification/ocr_runtime/run_information_retention_eval.ps1
```

Use the output report to determine the next action according to the following gates:

1. **`backend_usable=false`**
   -> Do not modify OCR algorithms. Fix the runtime environment, dependencies, or change the default backend configuration.

2. **`backend usable` + `loss_rate <= 0.10`**
   -> OCR is **NOT** the current bottleneck. Do not tune OCR. Proceed to investigate information loss at `world` projection, `Gold` memory consumption, or `Recall` agent utilization.

3. **`0.10 < loss_rate <= 0.30`**
   -> Borderline. First, audit the ground truth, check search tolerance, and verify index/query mechanics. Only if these are perfect should you consider tuning OCR parameters (e.g., detection side length).

4. **`loss_rate > 0.30`**
   -> **GATE PASSED**. OCR parameters, models, or image preprocessing may now be evaluated as optimization candidates. Any optimization must be proven by a lower `loss_rate` in the subsequent evaluation report.

5. **OCR Raw PASS (L2 exists) + L3/L4/L5 FAIL**
   -> **PROHIBITED**. Do not change OCR algorithms. The issue lies in world projection, compression, or context consumption. Fix the agent memory pipeline.

## References
- Must reference an active run ID from `verification/ocr_runtime/information_retention/<run-id>` when citing these metrics.
