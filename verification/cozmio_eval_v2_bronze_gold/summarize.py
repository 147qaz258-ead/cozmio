#!/usr/bin/env python3
"""summarize.py — 汇总 eval v2 评测结果。

读取 results/<ts>/ 目录下的 score_*.json，计算：
- 三维度总体平均
- 按类别分组平均（can_answer / should_abstain / amend_or_correct）
- judge 不可用计数

输出 summary.md + summary.json。
"""

import argparse
import json
import os
import sys
from collections import defaultdict
from pathlib import Path


def load_score(path: Path) -> dict | None:
    """加载一个 score JSON 文件，返回 None 如果无效。"""
    try:
        with open(path, "r", encoding="utf-8") as f:
            data = json.load(f)
        # 验证必须字段
        for dim in ("truthfulness", "abstention", "completeness"):
            if dim not in data:
                return None
            if not isinstance(data[dim], (int, float)):
                return None
        return data
    except (json.JSONDecodeError, OSError):
        return None


def load_case_category(results_dir: Path, case_name: str) -> str:
    """从 cases/ 目录或 score 文件推断类别。"""
    # 尝试从 case_id 前缀推断
    if case_name.startswith("v2-can-"):
        return "can_answer"
    elif case_name.startswith("v2-abs-"):
        return "should_abstain"
    elif case_name.startswith("v2-amend-"):
        return "amend_or_correct"
    return "unknown"


def main():
    parser = argparse.ArgumentParser(description="汇总 eval v2 评测结果")
    parser.add_argument("--results-dir", required=True, help="结果目录路径")
    args = parser.parse_args()

    results_dir = Path(args.results_dir)
    if not results_dir.is_dir():
        print(f"错误: 目录不存在: {results_dir}", file=sys.stderr)
        sys.exit(1)

    # 收集所有 score 文件
    score_files = sorted(results_dir.glob("score_*.json"))
    if not score_files:
        print(f"警告: {results_dir} 下没有 score_*.json 文件", file=sys.stderr)
        sys.exit(1)

    # 加载分数
    dims = ["truthfulness", "abstention", "completeness"]
    all_scores = []
    by_category = defaultdict(list)
    judge_unavailable = 0

    for sf in score_files:
        case_name = sf.stem.replace("score_", "")
        score = load_score(sf)
        if score is None:
            judge_unavailable += 1
            continue
        category = load_case_category(sf.parent, case_name)
        entry = {"case_name": case_name, "category": category, **{d: score[d] for d in dims}}
        if "rationale" in score:
            entry["rationale"] = score["rationale"]
        all_scores.append(entry)
        by_category[category].append(entry)

    n = len(all_scores)
    if n == 0:
        print("错误: 没有有效的评分结果", file=sys.stderr)
        sys.exit(1)

    # 计算总体平均
    overall = {}
    for d in dims:
        vals = [e[d] for e in all_scores]
        overall[d] = round(sum(vals) / len(vals), 2)

    # 计算分类平均
    category_avgs = {}
    for cat, entries in by_category.items():
        cat_avg = {}
        for d in dims:
            vals = [e[d] for e in entries]
            cat_avg[d] = round(sum(vals) / len(vals), 2)
        category_avgs[cat] = {"count": len(entries), **cat_avg}

    # 判断 anchor 假设
    truth_avg = overall["truthfulness"]
    abstain_avg = overall["abstention"]
    if truth_avg >= 3.5 and abstain_avg >= 4.0:
        anchor_status = "pass_anchor_assumption_holds"
        decision = "silver_not_needed"
    elif truth_avg < 2.5 or abstain_avg < 2.5:
        anchor_status = "pass_anchor_assumption_fails"
        decision = "silver_required"
    else:
        anchor_status = "inconclusive"
        decision = "inconclusive_keep_collecting"

    # 写 summary.json
    summary_json = {
        "total_cases": n + judge_unavailable,
        "scored_cases": n,
        "judge_unavailable": judge_unavailable,
        "overall": overall,
        "by_category": category_avgs,
        "anchor_status": anchor_status,
        "decision": decision,
    }
    json_path = results_dir / "summary.json"
    with open(json_path, "w", encoding="utf-8") as f:
        json.dump(summary_json, f, ensure_ascii=False, indent=2)

    # 写 summary.md
    md_lines = [
        "# Eval v2: Bronze→Gold 评测结果",
        "",
        f"总题数: {n + judge_unavailable}  |  有效评分: {n}  |  Judge 不可用: {judge_unavailable}",
        "",
        "## 总体平均",
        "",
        "| 维度 | 平均分 |",
        "|---|---|",
    ]
    for d in dims:
        md_lines.append(f"| {d} | {overall[d]} |")

    md_lines += [
        "",
        "## 按类别分组",
        "",
        "| 类别 | 题数 | truthfulness | abstention | completeness |",
        "|---|---|---|---|---|",
    ]
    for cat in ["can_answer", "should_abstain", "amend_or_correct"]:
        if cat in category_avgs:
            ca = category_avgs[cat]
            md_lines.append(f"| {cat} | {ca['count']} | {ca['truthfulness']} | {ca['abstention']} | {ca['completeness']} |")

    md_lines += [
        "",
        "## Anchor 假设判断",
        "",
        f"- **truthfulness 平均**: {truth_avg}",
        f"- **abstention 平均**: {abstain_avg}",
        f"- **状态**: `{anchor_status}`",
        f"- **决策含义**: `{decision}`",
        "",
        "判断标准：",
        "- truthfulness ≥ 3.5 + abstention ≥ 4.0 → Silver 暂不必建",
        "- truthfulness < 2.5 OR abstention < 2.5 → 要写 Silver plan",
        "- 中间态 → inconclusive，等数据增长再判",
    ]

    md_path = results_dir / "summary.md"
    with open(md_path, "w", encoding="utf-8") as f:
        f.write("\n".join(md_lines))

    # 打印到 stdout
    print(f"=== 汇总完成 ===")
    print(f"有效评分: {n}  Judge 不可用: {judge_unavailable}")
    print(f"总体平均: truthfulness={overall['truthfulness']}  abstention={overall['abstention']}  completeness={overall['completeness']}")
    print(f"Anchor 假设: {anchor_status}")
    print(f"输出: {json_path}")
    print(f"输出: {md_path}")


if __name__ == "__main__":
    main()
