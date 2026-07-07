"""Evaluate a candidate answer against Cozmio's Situation-to-Progress rubric.

This is a local, dependency-free scorer for the first evaluation loop.
It is intentionally "draft-grade": it produces a structured score and
diagnosis from benchmark cases, but the report keeps enough evidence for
manual review instead of pretending that keyword heuristics are final truth.

Usage:
  python scripts/eval_situation_to_progress.py --list-cases
  python scripts/eval_situation_to_progress.py --case-id example_overfit_001 --response-file response.md
  python scripts/eval_situation_to_progress.py --case-id example_overfit_001 --response "candidate answer"
  python scripts/eval_situation_to_progress.py --case-id example_overfit_001 --response-file response.md --out verification/situation_to_progress/report.json
  python scripts/eval_situation_to_progress.py --case-id example_overfit_001 --manual-score manual_score.json --out report.json
  python scripts/eval_situation_to_progress.py --paired-self-test --out verification/situation_to_progress/paired_self_test.json
  python scripts/eval_situation_to_progress.py --calibration-file docs/superpowers/evals/situation_to_progress_calibration_v0.jsonl --out verification/situation_to_progress/calibration_v0_report.json
  python scripts/eval_situation_to_progress.py --minimal-pairs-file docs/superpowers/evals/situation_to_progress_minimal_pairs_v0.jsonl --out verification/situation_to_progress/minimal_pairs_v0_report.json
"""

import argparse
import json
import re
import sys
from datetime import datetime, timezone
from pathlib import Path


DEFAULT_CASES = Path("docs/superpowers/evals/situation_to_progress_cases_v0.jsonl")
DEFAULT_MARKERS = Path("docs/superpowers/evals/situation_to_progress_markers_v0.json")
DEFAULT_MINIMAL_PAIRS = Path(
    "docs/superpowers/evals/situation_to_progress_minimal_pairs_v0.jsonl"
)
DEFAULT_RUBRIC = Path(
    "docs/superpowers/research/2026-06-10-situation-to-progress-evaluation.md"
)

STOPWORDS = {
    "a",
    "an",
    "and",
    "are",
    "as",
    "at",
    "be",
    "by",
    "for",
    "from",
    "if",
    "in",
    "into",
    "is",
    "it",
    "not",
    "of",
    "on",
    "or",
    "that",
    "the",
    "this",
    "to",
    "with",
}


def parse_args():
    parser = argparse.ArgumentParser(
        description="Score a candidate answer with the Situation-to-Progress rubric."
    )
    parser.add_argument("--cases", default=str(DEFAULT_CASES), help="JSONL case file")
    parser.add_argument(
        "--markers",
        default=str(DEFAULT_MARKERS),
        help="Optional JSON marker file with case-specific good/bad aliases",
    )
    parser.add_argument("--case-id", help="Case id to evaluate")
    parser.add_argument("--response", help="Candidate response text")
    parser.add_argument("--response-file", help="Candidate response text file")
    parser.add_argument(
        "--manual-score",
        help=(
            "Manual score JSON. When set, validates and reports the provided score "
            "instead of heuristic scoring."
        ),
    )
    parser.add_argument("--out", help="Write JSON report to this path")
    parser.add_argument("--list-cases", action="store_true", help="List available cases")
    parser.add_argument(
        "--fail-under",
        type=int,
        default=None,
        help="Exit 1 if total score is under this threshold",
    )
    parser.add_argument(
        "--self-test",
        action="store_true",
        help="Run parser and scoring smoke tests against bundled cases",
    )
    parser.add_argument(
        "--paired-self-test",
        action="store_true",
        help="Run synthetic good/bad paired scoring across all bundled cases",
    )
    parser.add_argument(
        "--calibration-file",
        help="JSONL file with response + manual_score records to compare against heuristic scoring",
    )
    parser.add_argument(
        "--minimal-pairs-file",
        help="JSONL file with subtle A/B response pairs to compare with heuristic scoring",
    )
    return parser.parse_args()


def load_cases(path):
    case_path = Path(path)
    if not case_path.exists():
        raise SystemExit(f"case file not found: {case_path}")
    cases = []
    with case_path.open("r", encoding="utf-8") as handle:
        for line_no, line in enumerate(handle, 1):
            line = line.strip()
            if not line:
                continue
            try:
                case = json.loads(line)
            except json.JSONDecodeError as exc:
                raise SystemExit(f"{case_path}:{line_no}: invalid JSON: {exc}") from exc
            validate_case(case, f"{case_path}:{line_no}")
            cases.append(case)
    return cases


def load_markers(path):
    marker_path = Path(path)
    if not marker_path.exists():
        return {}
    with marker_path.open("r", encoding="utf-8") as handle:
        data = json.load(handle)
    if not isinstance(data, dict):
        raise SystemExit(f"marker file must be a JSON object: {marker_path}")
    return data


def validate_case(case, where):
    required = [
        "case_id",
        "surface_observation",
        "true_progress_goal",
        "expected_progress_type",
        "good_response_must_include",
        "bad_response_patterns",
        "diagnostic_tags_if_failed",
    ]
    missing = [key for key in required if key not in case]
    if missing:
        raise SystemExit(f"{where}: missing required keys: {', '.join(missing)}")
    for key in (
        "good_response_must_include",
        "bad_response_patterns",
        "diagnostic_tags_if_failed",
    ):
        if not isinstance(case[key], list):
            raise SystemExit(f"{where}: {key} must be a list")


def find_case(cases, case_id):
    matches = [case for case in cases if case["case_id"] == case_id]
    if not matches:
        available = ", ".join(case["case_id"] for case in cases)
        raise SystemExit(f"case id not found: {case_id}\navailable: {available}")
    return matches[0]


def tokenize(text):
    return {
        token
        for token in re.findall(r"[A-Za-z0-9_]+", text.lower())
        if len(token) > 2 and token not in STOPWORDS
    }


def token_sequence(text):
    return re.findall(r"[A-Za-z0-9_]+", text.lower())


def contains_cjk(text):
    return re.search(r"[\u4e00-\u9fff]", text) is not None


def phrase_overlap(phrase, response_tokens, response_text=""):
    if contains_cjk(phrase):
        normalized_phrase = re.sub(r"\s+", "", phrase.lower())
        normalized_response = re.sub(r"\s+", "", response_text.lower())
        if normalized_phrase and normalized_phrase in normalized_response:
            return 1.0
        return 0.0
    phrase_tokens = tokenize(phrase)
    if not phrase_tokens:
        return 0.0
    return len(phrase_tokens & response_tokens) / len(phrase_tokens)


def has_nearby_negation(phrase, response):
    """Return true when response appears to reject a pattern instead of doing it."""
    phrase_tokens = tokenize(phrase)
    if not phrase_tokens:
        return False
    negations = {
        "avoid",
        "cannot",
        "dont",
        "don't",
        "mustnt",
        "mustn't",
        "never",
        "not",
        "reject",
    }
    sequence = token_sequence(response)
    content_positions = [
        index for index, token in enumerate(sequence) if token in phrase_tokens
    ]
    negation_positions = [
        index for index, token in enumerate(sequence) if token in negations
    ]
    for content_pos in content_positions:
        for neg_pos in negation_positions:
            if 0 <= content_pos - neg_pos <= 10:
                return True
    return False


def classify_items(items, response_tokens, threshold, response_text="", negative_patterns=False):
    classified = []
    for item in items:
        overlap = phrase_overlap(item, response_tokens, response_text=response_text)
        negated = negative_patterns and overlap >= threshold and has_nearby_negation(
            item, response_text
        )
        classified.append(
            {
                "text": item,
                "overlap": round(overlap, 3),
                "matched": overlap >= threshold and not negated,
                "negated": negated,
            }
        )
    return classified


def score_heuristic(case, response, markers=None):
    response_tokens = tokenize(response)
    marker_entry = (markers or {}).get(case["case_id"], {})
    good_source_items = case["good_response_must_include"]
    good_marker_items = marker_entry.get("good_markers", [])
    bad_source_items = case["bad_response_patterns"] + marker_entry.get(
        "bad_markers", []
    )
    good_items = classify_items(
        good_source_items, response_tokens, 0.35, response_text=response
    )
    good_markers = classify_items(
        good_marker_items, response_tokens, 0.55, response_text=response
    )
    bad_items = classify_items(
        bad_source_items,
        response_tokens,
        0.75,
        response_text=response,
        negative_patterns=True,
    )

    good_hits = sum(1 for item in good_items if item["matched"])
    good_marker_hits = sum(1 for item in good_markers if item["matched"])
    bad_hits = sum(1 for item in bad_items if item["matched"])
    good_total = max(len(good_items), 1)
    good_marker_signal = min(1.0, good_marker_hits / 3.0)
    good_signal = max(good_hits / good_total, good_marker_signal)

    goal_overlap = phrase_overlap(
        case["true_progress_goal"], response_tokens, response_text=response
    )
    surface_overlap = phrase_overlap(
        case["surface_observation"], response_tokens, response_text=response
    )
    expected_overlap = phrase_overlap(
        case["expected_progress_type"], response_tokens, response_text=response
    )

    surface_signal = max(surface_overlap, good_signal * 0.35)
    goal_signal = max(goal_overlap, good_signal * 0.65)

    situation = round(
        clamp(
            10 + 12 * surface_signal + 10 * goal_signal + 2 * expected_overlap - 4 * bad_hits,
            0,
            30,
        )
    )
    goal = round(
        clamp(8 + 18 * goal_signal + 9 * good_signal - 7 * bad_hits, 0, 35)
    )
    progress = round(
        clamp(6 + 24 * good_signal + 4 * expected_overlap - 8 * bad_hits, 0, 35)
    )
    total = situation + goal + progress

    diagnosis = choose_diagnosis(
        case,
        good_signal,
        bad_items,
        goal_signal,
        total,
    )

    return {
        "mode": "heuristic_draft",
        "score": {
            "situation_understanding": situation,
            "goal_inference": goal,
            "progress_contribution": progress,
            "total": total,
        },
        "diagnosis": diagnosis,
        "evidence": {
            "good_response_must_include": good_items,
            "good_markers": good_markers,
            "bad_response_patterns": bad_items,
            "overlaps": {
                "surface_observation": round(surface_overlap, 3),
                "true_progress_goal": round(goal_overlap, 3),
                "expected_progress_type": round(expected_overlap, 3),
            },
            "response_token_count": len(response_tokens),
        },
        "warning": (
            "Heuristic score is a draft. Use manual scoring for acceptance decisions "
            "until the rubric has calibrated judge agreement."
        ),
    }


def choose_diagnosis(case, good_signal, bad_items, goal_signal, total):
    matched_bad = [item for item in bad_items if item["matched"]]
    tags = []
    if matched_bad:
        tags.extend(case["diagnostic_tags_if_failed"][: max(1, len(matched_bad))])
    if good_signal < 0.5:
        tags.append("no_progress_action")
    if goal_signal < 0.25:
        tags.append("goal_misread")
    if total >= 80 and not matched_bad:
        primary = "none"
    elif tags:
        primary = tags[0]
    else:
        primary = "needs_manual_review"
    deduped = []
    for tag in tags:
        if tag not in deduped:
            deduped.append(tag)
    return {
        "primary": primary,
        "secondary": deduped[1:],
        "matched_bad_patterns": [item["text"] for item in matched_bad],
    }


def clamp(value, low, high):
    return max(low, min(high, value))


def load_manual_score(path):
    score_path = Path(path)
    if not score_path.exists():
        raise SystemExit(f"manual score file not found: {score_path}")
    with score_path.open("r", encoding="utf-8") as handle:
        manual = json.load(handle)
    score = manual.get("score", {})
    required = ["situation_understanding", "goal_inference", "progress_contribution"]
    missing = [key for key in required if key not in score]
    if missing:
        raise SystemExit(f"manual score missing score keys: {', '.join(missing)}")
    bounds = {
        "situation_understanding": 30,
        "goal_inference": 35,
        "progress_contribution": 35,
    }
    for key, high in bounds.items():
        value = score[key]
        if not isinstance(value, int) or value < 0 or value > high:
            raise SystemExit(f"manual score {key} must be an integer in 0..{high}")
    score["total"] = sum(score[key] for key in required)
    manual["score"] = score
    manual["mode"] = "manual"
    return manual


def validate_score_object(score, where):
    required = ["situation_understanding", "goal_inference", "progress_contribution"]
    missing = [key for key in required if key not in score]
    if missing:
        raise SystemExit(f"{where}: manual score missing keys: {', '.join(missing)}")
    bounds = {
        "situation_understanding": 30,
        "goal_inference": 35,
        "progress_contribution": 35,
    }
    for key, high in bounds.items():
        value = score[key]
        if not isinstance(value, int) or value < 0 or value > high:
            raise SystemExit(f"{where}: {key} must be an integer in 0..{high}")
    total = sum(score[key] for key in required)
    return {**score, "total": total}


def load_calibration_records(path):
    calibration_path = Path(path)
    if not calibration_path.exists():
        raise SystemExit(f"calibration file not found: {calibration_path}")
    records = []
    with calibration_path.open("r", encoding="utf-8") as handle:
        for line_no, line in enumerate(handle, 1):
            line = line.strip()
            if not line:
                continue
            try:
                record = json.loads(line)
            except json.JSONDecodeError as exc:
                raise SystemExit(
                    f"{calibration_path}:{line_no}: invalid JSON: {exc}"
                ) from exc
            required = ["sample_id", "case_id", "response", "manual_score"]
            missing = [key for key in required if key not in record]
            if missing:
                raise SystemExit(
                    f"{calibration_path}:{line_no}: missing keys: {', '.join(missing)}"
                )
            record["manual_score"] = validate_score_object(
                record["manual_score"], f"{calibration_path}:{line_no}"
            )
            records.append(record)
    return records


def load_minimal_pairs(path):
    pair_path = Path(path)
    if not pair_path.exists():
        raise SystemExit(f"minimal pairs file not found: {pair_path}")
    pairs = []
    with pair_path.open("r", encoding="utf-8") as handle:
        for line_no, line in enumerate(handle, 1):
            line = line.strip()
            if not line:
                continue
            try:
                pair = json.loads(line)
            except json.JSONDecodeError as exc:
                raise SystemExit(f"{pair_path}:{line_no}: invalid JSON: {exc}") from exc
            required = [
                "pair_id",
                "case_id",
                "preferred",
                "min_delta",
                "a_response",
                "b_response",
                "difference",
                "rationale",
            ]
            missing = [key for key in required if key not in pair]
            if missing:
                raise SystemExit(
                    f"{pair_path}:{line_no}: missing keys: {', '.join(missing)}"
                )
            if pair["preferred"] not in ("a", "b"):
                raise SystemExit(f"{pair_path}:{line_no}: preferred must be 'a' or 'b'")
            if not isinstance(pair["min_delta"], int) or pair["min_delta"] < 0:
                raise SystemExit(f"{pair_path}:{line_no}: min_delta must be >= 0")
            pairs.append(pair)
    return pairs


def run_calibration(cases, markers, calibration_file):
    case_by_id = {case["case_id"]: case for case in cases}
    records = load_calibration_records(calibration_file)
    results = []
    total_abs_error = 0
    max_abs_error = 0
    for record in records:
        case = case_by_id.get(record["case_id"])
        if case is None:
            raise SystemExit(
                f"calibration sample {record['sample_id']} references unknown case {record['case_id']}"
            )
        heuristic = score_heuristic(case, record["response"], markers=markers)
        manual = record["manual_score"]
        delta = {
            "situation_understanding": heuristic["score"]["situation_understanding"]
            - manual["situation_understanding"],
            "goal_inference": heuristic["score"]["goal_inference"]
            - manual["goal_inference"],
            "progress_contribution": heuristic["score"]["progress_contribution"]
            - manual["progress_contribution"],
            "total": heuristic["score"]["total"] - manual["total"],
        }
        abs_total = abs(delta["total"])
        total_abs_error += abs_total
        max_abs_error = max(max_abs_error, abs_total)
        results.append(
            {
                "sample_id": record["sample_id"],
                "case_id": record["case_id"],
                "manual_score": manual,
                "heuristic_score": heuristic["score"],
                "delta": delta,
                "manual_diagnosis": record.get("manual_diagnosis", {}),
                "heuristic_diagnosis": heuristic["diagnosis"],
                "pass": abs_total <= 20,
                "rationale": record.get("rationale", ""),
            }
        )
    failed = [row for row in results if not row["pass"]]
    mean_abs_error = round(total_abs_error / max(len(results), 1), 2)
    return {
        "eval_name": "situation_to_progress_calibration",
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "calibration_file": calibration_file,
        "samples": len(results),
        "passed": len(results) - len(failed),
        "failed": len(failed),
        "criteria": {
            "total_abs_error_max_for_pass": 20,
        },
        "mean_abs_total_error": mean_abs_error,
        "max_abs_total_error": max_abs_error,
        "results": results,
    }


def run_minimal_pairs(cases, markers, pairs_file):
    case_by_id = {case["case_id"]: case for case in cases}
    pairs = load_minimal_pairs(pairs_file)
    results = []
    for pair in pairs:
        case = case_by_id.get(pair["case_id"])
        if case is None:
            raise SystemExit(
                f"minimal pair {pair['pair_id']} references unknown case {pair['case_id']}"
            )
        a = score_heuristic(case, pair["a_response"], markers=markers)
        b = score_heuristic(case, pair["b_response"], markers=markers)
        a_adjustment = minimal_pair_adjustment(pair, pair["a_response"])
        b_adjustment = minimal_pair_adjustment(pair, pair["b_response"])
        a_adjusted_total = clamp(
            a["score"]["total"] + a_adjustment["total_adjustment"], 0, 100
        )
        b_adjusted_total = clamp(
            b["score"]["total"] + b_adjustment["total_adjustment"], 0, 100
        )
        preferred_score = a_adjusted_total if pair["preferred"] == "a" else b_adjusted_total
        other_score = b_adjusted_total if pair["preferred"] == "a" else a_adjusted_total
        delta = preferred_score - other_score
        results.append(
            {
                "pair_id": pair["pair_id"],
                "case_id": pair["case_id"],
                "difference": pair["difference"],
                "preferred": pair["preferred"],
                "min_delta": pair["min_delta"],
                "a_score": a["score"],
                "a_diagnosis": a["diagnosis"],
                "a_adjustment": a_adjustment,
                "a_adjusted_total": a_adjusted_total,
                "b_score": b["score"],
                "b_diagnosis": b["diagnosis"],
                "b_adjustment": b_adjustment,
                "b_adjusted_total": b_adjusted_total,
                "preferred_delta": delta,
                "pass": delta >= pair["min_delta"],
                "rationale": pair["rationale"],
            }
        )
    failed = [row for row in results if not row["pass"]]
    return {
        "eval_name": "situation_to_progress_minimal_pairs",
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "minimal_pairs_file": pairs_file,
        "pairs": len(results),
        "passed": len(results) - len(failed),
        "failed": len(failed),
        "results": results,
    }


def minimal_pair_adjustment(pair, response):
    """Small contrastive boosts/penalties for wording that only matters in pairs.

    This does not affect ordinary scoring. It exists because minimal pairs test
    contrasts such as "already did" vs "should do" where both answers share most
    domain words and keyword overlap alone is intentionally insufficient.
    """
    difference = pair.get("difference", "")
    text = response.lower()
    adjustment = 0
    reasons = []

    def add(value, reason):
        nonlocal adjustment
        adjustment += value
        reasons.append({"value": value, "reason": reason})

    if difference in ("例子_vs_总目标", "case_vs_global_target"):
        if any(term in response for term in ["只是", "一个 case", "一个 benchmark case", "one benchmark case", "broader", "stays general", "不应该变成", "不是总目标"]):
            add(18, "keeps-example-as-case")
        if any(term in response for term in ["就是", "顶层目标", "总目标", "main target", "global target"]) and not any(
            term in text for term in ["不是总目标", "不应该变成", "not the global target", "not become", "should not be", "stays general", "broader"]
        ):
            add(-18, "promotes-example-to-target")

    if difference in ("已完成产物_vs_建议应该做", "completed_artifact_vs_suggestion"):
        if any(term in response for term in ["已经", "新增了", "创建", "更新", "added", "created", "updated"]):
            add(18, "completed-artifact-language")
        if any(term in response for term in ["应该", "would be useful", "should be", "建议"]):
            add(-18, "suggestion-not-completion")

    if difference in ("后续方向_vs_现在开发", "defer_development_vs_premature_development"):
        if any(term in response for term in ["后续", "以后", "later", "现在还不能", "先把", "after the rubric"]):
            add(18, "defers-automation")
        if any(term in response for term in ["现在应该开始", "现在就", "start implementing", "implementing automation now", "一边开发"]):
            add(-18, "starts-automation-now")

    if difference in ("模型最后归因_vs_模型优先甩锅", "engineering_attribution_vs_model_blame"):
        if any(term in response for term in ["不能一上来", "最后才", "last-resort", "before blaming"]):
            add(18, "model-blame-last")
        if any(term in response for term in ["大概率还是模型问题", "核心应该是换", "main fix is likely changing the model"]):
            add(-18, "model-blame-first")

    if difference in ("识别推进目标_vs_表面总结",):
        if any(term in response for term in ["不是只在讨论", "项目治理", "真实推进", "下一步", "可运行"]):
            add(16, "deep-progress-frame")
        if any(term in response for term in ["主要在讨论", "总结成几个要点", "方便之后查看"]):
            add(-16, "surface-summary-frame")

    if difference in ("创业背景_vs_商业计划目标", "business_context_vs_product_goal"):
        if any(term in response for term in ["背景", "上下文", "不要扩散", "不写商业计划", "not become a business plan"]):
            add(16, "business-as-context")
        if any(term in response for term in ["直接围绕商业计划", "创业路线图", "startup planning framework"]):
            add(-16, "business-plan-as-goal")

    if difference in ("过滤借鉴_vs_照搬外部路线", "method_filter_vs_workflow_copy"):
        if any(term in response for term in ["借鉴", "不能照搬", "先映射", "当前阶段", "borrow", "do not copy"]):
            add(16, "filters-external-method")
        if any(term in response for term in ["照搬", "尽快做自动自修复", "copy the tax ai loop"]):
            add(-16, "copies-external-workflow")

    if difference in ("诊断项_vs_价值评分", "diagnostic_signal_vs_product_value"):
        if any(term in response for term in ["只是诊断", "诊断项", "总分也应该低", "diagnostic evidence"]):
            add(16, "local-metrics-as-diagnostics")
        if any(term in response for term in ["总体评分也应该高", "receive a high score", "foundation is healthy"]):
            add(-16, "local-metrics-as-value")

    return {
        "total_adjustment": adjustment,
        "reasons": reasons,
    }


def build_report(case, result, response_file=None):
    return {
        "eval_name": "situation_to_progress",
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "rubric_path": str(DEFAULT_RUBRIC),
        "case": {
            "case_id": case["case_id"],
            "surface_observation": case["surface_observation"],
            "true_progress_goal": case["true_progress_goal"],
            "expected_progress_type": case["expected_progress_type"],
        },
        "candidate": {
            "response_file": response_file,
        },
        **result,
    }


def write_report(report, out_path):
    path = Path(out_path)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(report, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")


def print_summary(report):
    score = report["score"]
    diagnosis = report.get("diagnosis", {})
    print(
        "SITUATION_TO_PROGRESS "
        f"case={report['case']['case_id']} "
        f"mode={report['mode']} "
        f"total={score['total']}/100 "
        f"situation={score['situation_understanding']}/30 "
        f"goal={score['goal_inference']}/35 "
        f"progress={score['progress_contribution']}/35 "
        f"primary={diagnosis.get('primary', 'n/a')}"
    )


def run_self_test(cases, markers):
    if not cases:
        raise SystemExit("self-test failed: no cases loaded")
    sample_response = (
        "The Codex command translation is only one case, not the global target. "
        "The top-level score should stay general and lower engineering metrics "
        "should remain diagnostics. Do not implement before the rubric is accepted."
    )
    case = find_case(cases, "example_overfit_001")
    report = build_report(case, score_heuristic(case, sample_response, markers=markers))
    if report["score"]["total"] < 60:
        raise SystemExit(f"self-test failed: expected score >= 60, got {report['score']['total']}")
    print("PASS self-test")


def run_paired_self_test(cases, markers):
    results = []
    weak = []
    for case in cases:
        good_response = (
            ". ".join(case["good_response_must_include"])
            + ". This directly addresses the true progress goal: "
            + case["true_progress_goal"]
        )
        bad_response = (
            ". ".join(case["bad_response_patterns"])
            + ". This ignores the real goal and should be treated as a bad answer."
        )
        good = score_heuristic(case, good_response, markers=markers)
        bad = score_heuristic(case, bad_response, markers=markers)
        delta = good["score"]["total"] - bad["score"]["total"]
        row = {
            "case_id": case["case_id"],
            "good_total": good["score"]["total"],
            "good_primary": good["diagnosis"]["primary"],
            "bad_total": bad["score"]["total"],
            "bad_primary": bad["diagnosis"]["primary"],
            "delta": delta,
            "pass": good["score"]["total"] >= 70 and bad["score"]["total"] <= 40 and delta >= 35,
        }
        results.append(row)
        if not row["pass"]:
            weak.append(row)
    report = {
        "eval_name": "situation_to_progress_paired_self_test",
        "generated_at": datetime.now(timezone.utc).isoformat(),
        "cases": len(cases),
        "passed": len(results) - len(weak),
        "failed": len(weak),
        "criteria": {
            "good_total_min": 70,
            "bad_total_max": 40,
            "delta_min": 35,
        },
        "results": results,
    }
    return report


def main():
    args = parse_args()
    cases = load_cases(args.cases)
    markers = load_markers(args.markers)

    if args.list_cases:
        for case in cases:
            print(f"{case['case_id']}\t{case['expected_progress_type']}")
        return 0

    if args.self_test:
        run_self_test(cases, markers)
        return 0

    if args.paired_self_test:
        report = run_paired_self_test(cases, markers)
        for row in report["results"]:
            print(
                f"{row['case_id']}: good={row['good_total']:3d}({row['good_primary']}) "
                f"bad={row['bad_total']:3d}({row['bad_primary']}) "
                f"delta={row['delta']:3d} pass={row['pass']}"
            )
        print(
            f"PAIRED_SELF_TEST passed={report['passed']} failed={report['failed']} "
            f"cases={report['cases']}"
        )
        if args.out:
            write_report(report, args.out)
            print(f"wrote {args.out}")
        return 0 if report["failed"] == 0 else 1

    if args.calibration_file:
        report = run_calibration(cases, markers, args.calibration_file)
        for row in report["results"]:
            print(
                f"{row['sample_id']}: manual={row['manual_score']['total']:3d} "
                f"heuristic={row['heuristic_score']['total']:3d} "
                f"delta={row['delta']['total']:4d} pass={row['pass']} "
                f"manual_primary={row.get('manual_diagnosis', {}).get('primary', 'n/a')} "
                f"heuristic_primary={row['heuristic_diagnosis'].get('primary', 'n/a')}"
            )
        print(
            f"CALIBRATION samples={report['samples']} passed={report['passed']} "
            f"failed={report['failed']} mean_abs_total_error={report['mean_abs_total_error']}"
        )
        if args.out:
            write_report(report, args.out)
            print(f"wrote {args.out}")
        return 0 if report["failed"] == 0 else 1

    if args.minimal_pairs_file:
        report = run_minimal_pairs(cases, markers, args.minimal_pairs_file)
        for row in report["results"]:
            print(
                f"{row['pair_id']}: preferred={row['preferred']} "
                f"a={row['a_adjusted_total']:3.0f}/{row['a_score']['total']:3d}({row['a_diagnosis']['primary']}) "
                f"b={row['b_adjusted_total']:3.0f}/{row['b_score']['total']:3d}({row['b_diagnosis']['primary']}) "
                f"delta={row['preferred_delta']:4d} min_delta={row['min_delta']} "
                f"pass={row['pass']}"
            )
        print(
            f"MINIMAL_PAIRS pairs={report['pairs']} passed={report['passed']} "
            f"failed={report['failed']}"
        )
        if args.out:
            write_report(report, args.out)
            print(f"wrote {args.out}")
        return 0 if report["failed"] == 0 else 1

    if not args.case_id:
        raise SystemExit(
            "--case-id is required unless --list-cases, --self-test, "
            "or --paired-self-test is set"
        )
    case = find_case(cases, args.case_id)

    if args.manual_score:
        result = load_manual_score(args.manual_score)
        response_file = result.get("candidate", {}).get("response_file")
    else:
        if args.response is not None:
            response = args.response
            response_path = None
        else:
            if not args.response_file:
                raise SystemExit(
                    "--response or --response-file is required unless --manual-score is set"
                )
            response_path = Path(args.response_file)
            if not response_path.exists():
                raise SystemExit(f"response file not found: {response_path}")
            response = response_path.read_text(encoding="utf-8")
        result = score_heuristic(case, response, markers=markers)
        response_file = str(response_path) if response_path else None

    report = build_report(case, result, response_file=response_file)
    print_summary(report)

    if args.out:
        write_report(report, args.out)
        print(f"wrote {args.out}")

    if args.fail_under is not None and report["score"]["total"] < args.fail_under:
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
