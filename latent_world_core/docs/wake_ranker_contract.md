# Wake Ranker Contract

`WakeRanker.rank(event, context, candidates)` sorts candidate anchors plus
`NULL_ANCHOR`.

The ranker must:

- Allow `NULL_ANCHOR` to win.
- Return ordered `RankedAnchor` items with `anchor_id`, `rank`, and `reason_text`.
- Avoid numeric reliability fields on the public ranking object.
- Avoid UI text, UI actions, model calls, or surface decisions.

The ranker may use lexical or learned retrieval signals internally, but the
core decision is represented by order and reason text, not by a confidence
claim.
