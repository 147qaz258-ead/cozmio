# Redlines

This slice keeps the wake core bounded.

- No independent trigger layer.
- No mechanical signal directly decides surfacing.
- No high-frequency LLM judge for every event.
- No one-off scene rule pretending to be general proactivity.
- Retrieval returns anchors only; it does not decide surface/null.
- Ranker sorts anchors and can choose `NULL`; it does not produce UI text.
- WakeDecision has no `score`, `confidence`, `surface_allowed`, or
  `surface_text`.
- Surface behavior belongs to adapter layers after WakeDecision, not core.

Run `python scripts/redline_check.py --output artifacts/` from
`latent_world_core/` for the mechanical check.
