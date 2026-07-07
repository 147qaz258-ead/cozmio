from __future__ import annotations

from wake_core.arena import ArenaResult


def explain_error(result: ArenaResult) -> str:
    if result.top1_correct:
        return "pass"
    if result.gold_winner not in result.decision.ranked_anchor_ids:
        return "retrieval"
    if result.decision.winner_anchor_id == "NULL" and result.gold_winner != "NULL":
        return "null"
    if result.gold_winner == "NULL" and result.decision.winner_anchor_id != "NULL":
        return "ranker"
    return "ranker"


def error_summary(results: list[ArenaResult]) -> dict[str, int]:
    summary: dict[str, int] = {}
    for result in results:
        layer = explain_error(result)
        summary[layer] = summary.get(layer, 0) + 1
    return summary
