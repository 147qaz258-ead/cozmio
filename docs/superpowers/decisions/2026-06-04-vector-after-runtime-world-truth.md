# Vector After Runtime World Truth

> Date: 2026-06-04
> Status: Active
> Context: Stage 1.19 Runtime World Truth And Projection Contract

## Decision

`vector_search` is blocked as a Recall tool until RP-1 through RP-4 of Stage 1.19 pass.

Vector remains **representation infrastructure**, not retrieval infrastructure. Its first allowed use is over stable `screen_memory` ranges, not over markdown dumps.

## Gate Condition

`vector_search` may be added to Recall only when all of:

1. `verify_runtime_world_truth.ps1` exits 0 (runtime world files use index projection, no fenced OCR, within budgets)
2. `verify_world_projection_readability.ps1` exits 0 (projection lines contain frame/range refs and mechanical context)
3. `verify_capture_control_truth.ps1` exits 0 (capture loop control disclosed)
4. `screen_memory.db` has at least 1 hour of stable frame data

## Allowed First Vector Applications

After this gate passes, the following vector uses are permitted:

- **Near-duplicate OCR range detection**: cluster similar OCR ranges to avoid redundant processing
- **Range clustering**: group temporally or semantically adjacent `screen_memory:range` segments
- **OCR noise-distance measurement**: measure embedding distance between OCR variants of the same screen region
- **Embedding signature/version report**: track which embedding model and version produced which vectors

## Disallowed First Vector Applications

The following are explicitly blocked until a separate product decision proves them necessary:

- **Recall semantic search over giant markdown**: vector search over `world/current.md` or `world/days/<date>.md` content would search over projections, not Bronze. This inverts the data flow.
- **Curator memory admission based on semantic importance**: Curator admission must remain mechanical (trace token count, feedback count, file size). Vector-based importance scoring introduces a semantic gate that violates the Bronze/Silver/Gold boundary.
- **Automatic memory write based on vector score**: writing to `memory/` based on vector similarity would let the embedding model decide what's important, not the agent.

## Rationale

From `docs/superpowers/specs/2026-06-04-vector-embedding-technology-report.md`:

> Vector is representation, not retrieval. Cozmio's current need is a stable, self-contained, production-ready vector module that works at small scale for offline analysis and as a building block.

The runtime world projection must be stable and proven (thin refs, no OCR dumps, bounded files) before vector search is layered on top. Otherwise vector would index stale full-OCR dumps and create a second, divergent source of truth.

## References

- Plan: `docs/superpowers/plans/2026-06-04-stage1-19-runtime-world-truth-and-projection-contract-plan.md`
- Spec: `docs/superpowers/specs/2026-06-04-vector-embedding-technology-report.md`
- Anchor: `docs/superpowers/specs/2026-05-25-bronze-silver-gold-anchor.md`
