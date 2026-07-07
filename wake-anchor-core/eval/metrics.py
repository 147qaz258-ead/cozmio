from __future__ import annotations

from wake_core.arena import ArenaResult


def anchor_recall_at_k(results: list[ArenaResult], k: int) -> float:
    if not results:
        return 0.0
    hits = 0
    for result in results:
        if result.gold_winner in result.decision.ranked_anchor_ids[:k]:
            hits += 1
    return hits / len(results)


def top1_anchor_accuracy(results: list[ArenaResult]) -> float:
    if not results:
        return 0.0
    hits = sum(1 for result in results if result.top1_correct)
    return hits / len(results)


def null_anchor_accuracy(results: list[ArenaResult]) -> float:
    null_results = [result for result in results if result.gold_winner == "NULL"]
    if not null_results:
        return 0.0
    hits = sum(
        1
        for result in null_results
        if result.decision.winner_anchor_id == "NULL" and result.decision.decision_type == "null"
    )
    return hits / len(null_results)


def false_wake_rate(results: list[ArenaResult]) -> float:
    null_results = [result for result in results if result.gold_winner == "NULL"]
    if not null_results:
        return 0.0
    misses = sum(1 for result in null_results if result.decision.decision_type == "surface")
    return misses / len(null_results)


def missed_wake_rate(results: list[ArenaResult]) -> float:
    non_null_results = [result for result in results if result.gold_winner != "NULL"]
    if not non_null_results:
        return 0.0
    misses = sum(1 for result in non_null_results if result.decision.decision_type == "null")
    return misses / len(non_null_results)


def all_metrics(results: list[ArenaResult]) -> dict[str, float | int]:
    return {
        "sample_count": len(results),
        "anchor_recall_at_5": anchor_recall_at_k(results, 5),
        "anchor_recall_at_10": anchor_recall_at_k(results, 10),
        "top1_anchor_accuracy": top1_anchor_accuracy(results),
        "null_anchor_accuracy": null_anchor_accuracy(results),
        "false_wake_rate": false_wake_rate(results),
        "missed_wake_rate": missed_wake_rate(results),
    }
