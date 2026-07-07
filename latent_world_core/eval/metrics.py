from __future__ import annotations

import statistics
from collections import Counter

from latent_world_core.null_anchor import NULL_ANCHOR
from latent_world_core.arena import ArenaResult, ArenaSample
from latent_world_core.surface_adapter import GENERIC_HELP_PHRASES, _GENERIC_HELP_PATTERN


def anchor_recall_at_k(results: list[ArenaResult], k: int) -> float:
    if not results:
        return 0.0
    hits = sum(1 for result in results if result.gold_winner in result.ranked_anchor_ids[:k])
    return hits / len(results)


def top1_anchor_accuracy(results: list[ArenaResult]) -> float:
    if not results:
        return 0.0
    hits = sum(1 for result in results if result.correct)
    return hits / len(results)


def null_anchor_accuracy(results: list[ArenaResult]) -> float:
    null_results = [result for result in results if result.gold_winner == NULL_ANCHOR.id]
    if not null_results:
        return 0.0
    hits = sum(1 for result in null_results if result.decision_type == "null")
    return hits / len(null_results)


def false_wake_rate(results: list[ArenaResult]) -> float:
    null_results = [result for result in results if result.gold_winner == NULL_ANCHOR.id]
    if not null_results:
        return 0.0
    misses = sum(1 for result in null_results if result.decision_type == "surface")
    return misses / len(null_results)


def missed_wake_rate(results: list[ArenaResult]) -> float:
    non_null_results = [result for result in results if result.gold_winner != NULL_ANCHOR.id]
    if not non_null_results:
        return 0.0
    misses = sum(1 for result in non_null_results if result.decision_type == "null")
    return misses / len(non_null_results)


def anchor_recall_at_1(results: list[ArenaResult]) -> float:
    """Recall at K=1: fraction of results where gold_winner is the top-ranked anchor."""
    return anchor_recall_at_k(results, 1)


def avg_retrieval_latency_ms(results: list[ArenaResult]) -> float:
    """Average retrieval latency across arena results.

    Reads ``latency_ms`` from ArenaResult if present (requires the arena
    runner to populate it).  Returns 0.0 when no latency data is available.
    """
    latencies = [float(r.latency_ms) for r in results if getattr(r, "latency_ms", None) is not None]
    if not latencies:
        return 0.0
    return statistics.mean(latencies)


def retrieval_latency_p95_ms(results: list[ArenaResult]) -> float:
    """P95 retrieval latency across arena results."""
    latencies = [float(r.latency_ms) for r in results if getattr(r, "latency_ms", None) is not None]
    if not latencies:
        return 0.0
    return _percentile(latencies, 95)


def null_anchor_always_included(results: list[ArenaResult]) -> bool:
    """Check whether NULL_ANCHOR is present in every result's ranked_anchor_ids."""
    if not results:
        return True
    return all(NULL_ANCHOR.id in r.ranked_anchor_ids for r in results)


def anchors_without_evidence_refs(samples: list[ArenaSample]) -> int:
    """Count anchors across samples that have no evidence_refs (should be 0)."""
    count = 0
    for sample in samples:
        for anchor in sample.anchors:
            if anchor.get("id") == NULL_ANCHOR.id:
                continue
            if not anchor.get("evidence_refs"):
                count += 1
    return count


def full_metrics(results: list[ArenaResult], samples: list[ArenaSample] | None = None) -> dict[str, float | bool | int]:
    base: dict[str, float | bool | int] = {
        "anchor_recall_at_1": anchor_recall_at_1(results),
        "anchor_recall_at_5": anchor_recall_at_k(results, 5),
        "anchor_recall_at_10": anchor_recall_at_k(results, 10),
        "top1_anchor_accuracy": top1_anchor_accuracy(results),
        "null_anchor_accuracy": null_anchor_accuracy(results),
        "false_wake_rate": false_wake_rate(results),
        "missed_wake_rate": missed_wake_rate(results),
        "avg_retrieval_latency_ms": avg_retrieval_latency_ms(results),
        "retrieval_latency_p95_ms": retrieval_latency_p95_ms(results),
        "null_anchor_always_included": null_anchor_always_included(results),
    }
    if samples is not None:
        base["anchors_without_evidence_refs"] = anchors_without_evidence_refs(samples)
    return base


def semantic_candidate_metrics(samples: list[ArenaSample]) -> dict[str, float]:
    candidates = [anchor for sample in samples for anchor in sample.anchors if anchor.get("id") != NULL_ANCHOR.id]
    texts = [str(anchor.get("text", "")).strip().lower() for anchor in candidates]
    duplicate_count = sum(count - 1 for count in Counter(texts).values() if count > 1)
    return {
        "semantic_candidate_count": float(len(candidates)),
        "candidates_without_refs": float(sum(1 for anchor in candidates if not anchor.get("evidence_refs"))),
        "candidates_from_empty_evidence": float(
            sum(1 for anchor in candidates if not str(anchor.get("text", "")).strip())
        ),
        "avg_refs_per_candidate": _avg_refs(candidates),
        "duplicate_candidates": float(duplicate_count),
        "forbidden_direct_decisions": float(sum(1 for anchor in candidates if _contains_direct_decision(anchor))),
    }


def anchor_metrics(samples: list[ArenaSample]) -> dict[str, float | bool]:
    anchors = [anchor for sample in samples for anchor in sample.anchors]
    non_null = [anchor for anchor in anchors if anchor.get("id") != NULL_ANCHOR.id]
    texts = [str(anchor.get("text", "")).strip().lower() for anchor in non_null]
    duplicate_count = sum(count - 1 for count in Counter(texts).values() if count > 1)
    anchor_count = len(non_null)
    existing_refs = {f"{sample.sample_id}:event" for sample in samples}
    orphan_count = 0
    for anchor in non_null:
        refs = anchor.get("evidence_refs", [])
        orphan_count += sum(1 for ref in refs if ref not in existing_refs)
    return {
        "anchor_count": float(anchor_count),
        "anchors_without_refs": float(sum(1 for anchor in non_null if not anchor.get("evidence_refs"))),
        "duplicate_anchor_rate": duplicate_count / anchor_count if anchor_count else 0.0,
        "merged_anchor_count": 0.0,
        "orphan_anchor_count": float(orphan_count),
        "null_anchor_present": any(anchor.get("id") == NULL_ANCHOR.id for anchor in anchors),
        "bad_anchor_count": float(sum(1 for anchor in non_null if _contains_direct_decision(anchor))),
    }


def _avg_refs(candidates: list[dict[str, object]]) -> float:
    if not candidates:
        return 0.0
    return sum(len(anchor.get("evidence_refs", [])) for anchor in candidates) / len(candidates)


def _contains_direct_decision(anchor: dict[str, object]) -> bool:
    text = str(anchor.get("text", "")).lower()
    forbidden_terms = ("show_popup", "toast", "alert", "surface now", "wake now", "弹窗", "直接提醒")
    return any(term in text for term in forbidden_terms)


# ---------------------------------------------------------------------------
# RP-36: Shadow Mode metrics
# ---------------------------------------------------------------------------


def shadow_metrics(decisions: list[dict[str, object]]) -> dict[str, object]:
    """Compute Shadow Mode evaluation metrics from a list of shadow log entries.

    Each entry is a dict as written by ShadowModeRunner.write_shadow_log,
    with keys: timestamp, event_id, event_text_snippet, candidates_count,
    winner_anchor_id, decision_type, reason_text, evidence_refs.

    Optionally, entries may include ``latency_ms`` and ``error`` fields
    populated by the runner or an external harness.
    """
    if not decisions:
        return _empty_shadow_metrics()

    total = len(decisions)
    surface_count = sum(1 for d in decisions if d.get("decision_type") == "surface")
    null_count = sum(1 for d in decisions if d.get("decision_type") == "null")
    prepare_count = sum(1 for d in decisions if d.get("decision_type") == "prepare")
    error_count = sum(1 for d in decisions if d.get("error"))

    latencies = [float(d["latency_ms"]) for d in decisions if "latency_ms" in d and d["latency_ms"] is not None]
    avg_latency = statistics.mean(latencies) if latencies else 0.0
    p95_latency = _percentile(latencies, 95) if latencies else 0.0

    # Dangling refs: evidence_refs that reference event_ids not present in the
    # decision set (i.e. they point to events we never processed).
    known_event_ids = {d.get("event_id", "") for d in decisions}
    dangling = 0
    for d in decisions:
        for ref in d.get("evidence_refs", []):
            if ref not in known_event_ids and ref != d.get("winner_anchor_id", ""):
                dangling += 1

    return {
        "real_events_processed": total,
        "wake_decisions_generated": total,
        "surface_decisions": surface_count,
        "null_decisions": null_count,
        "prepare_decisions": prepare_count,
        "avg_latency_ms": round(avg_latency, 2),
        "p95_latency_ms": round(p95_latency, 2),
        "errors": error_count,
        "dangling_refs": dangling,
    }


def _empty_shadow_metrics() -> dict[str, object]:
    return {
        "real_events_processed": 0,
        "wake_decisions_generated": 0,
        "surface_decisions": 0,
        "null_decisions": 0,
        "prepare_decisions": 0,
        "avg_latency_ms": 0,
        "p95_latency_ms": 0,
        "errors": 0,
        "dangling_refs": 0,
    }


# ---------------------------------------------------------------------------
# RP-37: Surface Intent metrics
# ---------------------------------------------------------------------------


def surface_metrics(surface_intents: list[dict[str, object]]) -> dict[str, object]:
    """Compute Surface Intent evaluation metrics.

    Each entry is a dict representing a SurfaceIntent with keys:
    decision_type, winner_anchor_id, message, allowed_actions.

    Optionally, entries may include ``evidence_basis`` (list of evidence ref
    strings) and ``rejudged`` (bool, set by an external LLM rejudge harness).
    """
    if not surface_intents:
        return _empty_surface_metrics()

    total = len(surface_intents)

    # Surface intents without a winner anchor (other than NULL)
    without_winner = sum(
        1 for s in surface_intents
        if s.get("winner_anchor_id") in (None, "", NULL_ANCHOR.id)
    )

    # Generic help message rate
    generic_count = sum(
        1 for s in surface_intents
        if _GENERIC_HELP_PATTERN.search(str(s.get("message", "")))
    )
    generic_rate = generic_count / total if total else 0.0

    # Messages missing evidence basis
    missing_evidence = sum(
        1 for s in surface_intents
        if not s.get("evidence_basis") and not s.get("evidence_refs")
    )

    # LLM rejudged decisions
    rejudged = sum(1 for s in surface_intents if s.get("rejudged"))

    return {
        "surface_generated_count": total,
        "surface_without_winner_anchor": without_winner,
        "generic_help_message_rate": round(generic_rate, 4),
        "messages_missing_evidence_basis": missing_evidence,
        "llm_rejudged_decision": rejudged,
    }


def _empty_surface_metrics() -> dict[str, object]:
    return {
        "surface_generated_count": 0,
        "surface_without_winner_anchor": 0,
        "generic_help_message_rate": 0.0,
        "messages_missing_evidence_basis": 0,
        "llm_rejudged_decision": 0,
    }


# ---------------------------------------------------------------------------
# RP-38: Controlled Surface metrics
# ---------------------------------------------------------------------------


def controlled_metrics(feedback: list[dict[str, object]]) -> dict[str, object]:
    """Compute Controlled Surface evaluation metrics from user feedback records.

    Each entry is a dict with keys:
    - decision_id: str
    - user_verdict: "accepted" | "dismissed" | "ignored" | None
    - posthoc_verdict: "wrong" | None  (optional, set by post-hoc review)
    - evidence_refs: list[str]  (optional)

    If user_verdict is missing/None, the surface is counted as "ignored".
    """
    if not feedback:
        return _empty_controlled_metrics()

    total = len(feedback)
    dismissed = sum(1 for f in feedback if f.get("user_verdict") == "dismissed")
    accepted = sum(1 for f in feedback if f.get("user_verdict") == "accepted")
    ignored = sum(1 for f in feedback if f.get("user_verdict") not in ("accepted", "dismissed"))
    posthoc_wrong = sum(1 for f in feedback if f.get("posthoc_verdict") == "wrong")
    without_evidence = sum(
        1 for f in feedback
        if not f.get("evidence_refs") and not f.get("evidence_basis")
    )

    return {
        "actual_surfaces": total,
        "user_dismissed": dismissed,
        "user_accepted": accepted,
        "user_ignored": ignored,
        "posthoc_marked_wrong": posthoc_wrong,
        "surface_without_evidence": without_evidence,
    }


def _empty_controlled_metrics() -> dict[str, object]:
    return {
        "actual_surfaces": 0,
        "user_dismissed": 0,
        "user_accepted": 0,
        "user_ignored": 0,
        "posthoc_marked_wrong": 0,
        "surface_without_evidence": 0,
    }


# ---------------------------------------------------------------------------
# Helpers
# ---------------------------------------------------------------------------


def _percentile(values: list[float], pct: int) -> float:
    """Compute the pct-th percentile using linear interpolation."""
    if not values:
        return 0.0
    sorted_vals = sorted(values)
    k = (pct / 100) * (len(sorted_vals) - 1)
    lower = int(k)
    upper = lower + 1
    if upper >= len(sorted_vals):
        return sorted_vals[-1]
    frac = k - lower
    return sorted_vals[lower] + frac * (sorted_vals[upper] - sorted_vals[lower])
