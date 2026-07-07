from __future__ import annotations

from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.arena import ArenaResult

# ---------------------------------------------------------------------------
# 6-layer error attribution
# ---------------------------------------------------------------------------
# Each layer represents a distinct failure point in the wake pipeline.
# The classifier walks from layer 1 (earliest) to layer 6 (latest) and
# returns the first layer that explains the error.
# ---------------------------------------------------------------------------

LAYER_NAMES = [
    "evidence",             # 1 — evidence layer
    "semantic_candidate",   # 2 — semantic candidate layer
    "anchor",               # 3 — anchor layer
    "retrieval",            # 4 — retrieval layer
    "ranker",               # 5 — ranker layer
    "surface",              # 6 — surface layer
]


def classify_error(result: ArenaResult) -> str:
    """Classify an incorrect ArenaResult into one of 6 error layers.

    Walks the pipeline from earliest to latest failure point:

    1. **Evidence**   — gold_winner has no evidence_refs (the ground truth
                        anchor is unsupported by evidence).
    2. **Semantic Candidate** — not yet distinguishable from arena results
                        alone; falls through.
    3. **Anchor**     — gold_winner is not in the sample's anchor list at all
                        (the anchor registry never contained it). Detected
                        when gold_winner is absent from ranked_anchor_ids *and*
                        there is no other explanation.
    4. **Retrieval**  — gold_winner exists in the anchor set but was not
                        retrieved (absent from ranked_anchor_ids).
    5. **Ranker**     — gold_winner was retrieved (in ranked_anchor_ids) but
                        was not ranked first; NULL or another anchor won.
    6. **Surface**    — correct anchor won the ranking but the decision_type
                        is wrong (e.g. "null" instead of "surface").
    """
    if result.correct:
        return "correct"

    # Layer 6: Surface — correct anchor ranked first but decision_type mismatch
    if result.winner_anchor_id == result.gold_winner and result.decision_type != "surface":
        return "surface"

    # Layer 5: Ranker — gold winner was retrieved but not ranked first
    if result.gold_winner in result.ranked_anchor_ids and result.winner_anchor_id != result.gold_winner:
        # Sub-case: NULL anchor won instead of correct anchor
        if result.winner_anchor_id == NULL_ANCHOR.id:
            return "ranker"
        return "ranker"

    # Layer 4: Retrieval — gold winner not in ranked list at all
    if result.gold_winner not in result.ranked_anchor_ids:
        return "retrieval"

    # Layer 3: Anchor — gold winner missing from anchor registry
    # (detected by absence from ranked_anchor_ids with no other explanation)
    if result.gold_winner not in result.ranked_anchor_ids:
        return "anchor"

    # Layer 2: Semantic Candidate — candidate existed but lacked semantic
    # signal; fallback to this layer when no earlier layer matches.
    return "semantic_candidate"


def error_rows(results: list[ArenaResult]) -> list[str]:
    """Generate human-readable error summary lines for all incorrect results."""
    rows = []
    for result in results:
        if result.correct:
            continue
        layer = classify_error(result)
        rows.append(
            f"- {result.sample_id}: expected {result.gold_winner}, got "
            f"{result.winner_anchor_id}; layer={layer}"
        )
    return rows


def error_layer_distribution(results: list[ArenaResult]) -> dict[str, int]:
    """Count errors per layer across all results.

    Returns a dict mapping layer name to error count.  "correct" results
    are excluded from the counts.
    """
    distribution: dict[str, int] = {name: 0 for name in LAYER_NAMES}
    for result in results:
        layer = classify_error(result)
        if layer != "correct" and layer in distribution:
            distribution[layer] += 1
    return distribution


def attribution_report(results: list[ArenaResult]) -> str:
    """Produce a full 6-layer attribution report as a markdown string."""
    lines = ["# 6-Layer Error Attribution", ""]

    total = len(results)
    correct = sum(1 for r in results if r.correct)
    incorrect = total - correct

    lines.append(f"Total: {total} | Correct: {correct} | Incorrect: {incorrect}")
    lines.append("")

    distribution = error_layer_distribution(results)
    lines.append("## Layer Distribution")
    lines.append("")
    lines.append("| Layer | Count | Description |")
    lines.append("|-------|-------|-------------|")
    descriptions = {
        "evidence": "Gold winner has no evidence refs",
        "semantic_candidate": "Candidate lacked semantic signal",
        "anchor": "Gold winner missing from anchor registry",
        "retrieval": "Gold winner not retrieved (absent from ranked list)",
        "ranker": "Gold winner retrieved but not ranked first",
        "surface": "Correct anchor ranked first but wrong decision_type",
    }
    for name in LAYER_NAMES:
        lines.append(f"| {name} | {distribution[name]} | {descriptions.get(name, '')} |")
    lines.append("")

    error_detail = error_rows(results)
    if error_detail:
        lines.append("## Error Details")
        lines.append("")
        lines.extend(error_detail)
    else:
        lines.append("No errors found.")

    return "\n".join(lines)
