# Evaluation Protocol

Wake Arena evaluates whether a given event and anchor registry produce the
expected winner or `NULL`.

Required outputs:

- `metrics.json`: `anchor_recall_at_5`, `anchor_recall_at_10`,
  `top1_anchor_accuracy`, `null_anchor_accuracy`, `false_wake_rate`,
  `missed_wake_rate`.
- `review_pack.md`: per-sample input/output summary and error rows.
- Candidate mode: structural candidate metrics.
- Anchor mode: structural anchor metrics.

Metric definitions:

- Anchor Recall@K: gold winner appears in the first K ranked ids.
- Top-1 Accuracy: winner id equals gold winner.
- Null Accuracy: gold `NULL` samples whose decision type is `null`.
- False Wake Rate: gold `NULL` samples surfaced by the core.
- Missed Wake Rate: non-null gold samples where `NULL` wins.
