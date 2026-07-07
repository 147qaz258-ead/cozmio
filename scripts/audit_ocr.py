"""Audit script for OCR pipeline health in screen_memory.db.

Outputs a comprehensive report:
- Frame counts and OCR status distribution
- OCR line statistics (total, empty, low-confidence)
- Top sample low-confidence rows
- Current backend if discoverable from runtime/config
- Database mtime

Exit codes:
  0 = success
  1 = database missing (unless --allow-missing)
  2 = done_without_ocr_lines > 0 and no inherited field exists
"""

import argparse
import json
import os
import sqlite3
import sys
from datetime import datetime, timezone
from pathlib import Path


def parse_args():
    p = argparse.ArgumentParser(description="Audit OCR pipeline health in screen_memory.db")
    default_root = os.environ.get("LOCALAPPDATA", "")
    p.add_argument(
        "--data-root",
        type=Path,
        default=Path(default_root) / "cozmio" if default_root else Path("."),
        help="Root data directory (default: %%LOCALAPPDATA%%/cozmio)",
    )
    p.add_argument("--out", type=Path, default=None, help="Write markdown output to this path")
    p.add_argument("--sample-limit", type=int, default=20, help="Number of low-confidence samples to show (default: 20)")
    p.add_argument("--allow-missing", action="store_true", help="Exit 0 if database is missing")
    return p.parse_args()


def discover_backend(data_root: Path) -> dict:
    """Try to discover OCR backend from config files."""
    info = {}
    # Try ocr_dependency_report.json
    dep_path = data_root / "screen_memory" / "ocr_dependency_report.json"
    if dep_path.exists():
        try:
            data = json.loads(dep_path.read_text(encoding="utf-8"))
            info["selected_candidate_id"] = data.get("selected_candidate_id")
            info["overall_status"] = data.get("overall_status")
            info["device_policy"] = data.get("device_policy")
            # Extract det_limit_side_len from candidates if present
            for c in data.get("candidates", []):
                if c.get("candidate_id") == info.get("selected_candidate_id"):
                    info["device"] = c.get("device")
                    info["det_limit_side_len"] = c.get("det_limit_side_len")
                    break
            # Config-sourced values from the dependency report
            if data.get("config_backend_id"):
                info["config_backend_id"] = data["config_backend_id"]
            if data.get("config_device"):
                info["config_device"] = data["config_device"]
            if data.get("config_det_limit_side_len") is not None:
                info["config_det_limit_side_len"] = data["config_det_limit_side_len"]
        except (json.JSONDecodeError, OSError):
            pass

    # Try daemon_owner.json
    daemon_path = data_root / "cache" / "ocr" / "daemon_owner.json"
    if daemon_path.exists():
        try:
            data = json.loads(daemon_path.read_text(encoding="utf-8"))
            info["backend_id"] = data.get("backend_id")
            info["device"] = data.get("device", info.get("device"))
        except (json.JSONDecodeError, OSError):
            pass

    # Try cozmio config file (config.json in the data root or parent)
    config_path = data_root / "config.json"
    if not config_path.exists():
        # Also try parent directory (data_root is typically screen_memory/)
        config_path = data_root.parent / "config.json" if data_root.name == "screen_memory" else config_path
    if config_path.exists():
        try:
            cfg = json.loads(config_path.read_text(encoding="utf-8"))
            ocr_section = cfg.get("ocr", {})
            if ocr_section:
                info["config_file"] = str(config_path)
                if "backend_id" in ocr_section:
                    info.setdefault("config_backend_id", ocr_section["backend_id"])
                if "device" in ocr_section:
                    info.setdefault("config_device", ocr_section["device"])
                if "det_limit_side_len" in ocr_section:
                    info.setdefault("config_det_limit_side_len", ocr_section["det_limit_side_len"])
                if "confidence_floor_for_world" in ocr_section:
                    info["config_confidence_floor"] = ocr_section["confidence_floor_for_world"]
        except (json.JSONDecodeError, OSError):
            pass

    return info


def run_audit(data_root: Path, sample_limit: int) -> dict:
    """Run the OCR audit and return structured results."""
    db_path = data_root / "screen_memory" / "screen_memory.db"
    result = {
        "db_path": str(db_path),
        "db_exists": db_path.exists(),
        "db_mtime": None,
        "frames_total": 0,
        "frames_by_ocr_status": {},
        "frames_with_ocr_lines": 0,
        "done_without_ocr_lines": 0,
        "duplicate_status_count": 0,
        "skipped_status_count": 0,
        "inherited_status_count": 0,
        "ocr_rows_total": 0,
        "ocr_rows_empty": 0,
        "ocr_rows_low_confidence": 0,
        "low_confidence_threshold": 0.5,
        "top_low_confidence": [],
        "backend": {},
    }

    if not db_path.exists():
        return result

    # Database mtime
    try:
        mtime_ts = db_path.stat().st_mtime
        result["db_mtime"] = datetime.fromtimestamp(mtime_ts, tz=timezone.utc).isoformat()
    except OSError:
        result["db_mtime"] = "unknown"

    # Backend discovery
    result["backend"] = discover_backend(data_root)

    conn = sqlite3.connect(str(db_path))
    conn.row_factory = sqlite3.Row
    cur = conn.cursor()

    # ── Frame counts ──
    cur.execute("SELECT COUNT(*) FROM frames")
    result["frames_total"] = cur.fetchone()[0]

    # ── Frames by ocr_status ──
    cur.execute("SELECT ocr_status, COUNT(*) as cnt FROM frames GROUP BY ocr_status ORDER BY cnt DESC")
    for row in cur.fetchall():
        status = row["ocr_status"]
        count = row["cnt"]
        result["frames_by_ocr_status"][status] = count
        # Count special statuses
        if status == "duplicate":
            result["duplicate_status_count"] = count
        elif status == "skipped":
            result["skipped_status_count"] = count
        elif status == "inherited":
            result["inherited_status_count"] = count

    # ── Frames with OCR lines ──
    cur.execute("SELECT COUNT(DISTINCT frame_id) FROM ocr_lines")
    result["frames_with_ocr_lines"] = cur.fetchone()[0]

    # ── Done frames without OCR lines ──
    cur.execute("""
        SELECT COUNT(*) FROM frames f
        WHERE f.ocr_status = 'done'
        AND NOT EXISTS (SELECT 1 FROM ocr_lines o WHERE o.frame_id = f.frame_id)
    """)
    result["done_without_ocr_lines"] = cur.fetchone()[0]

    # ── OCR rows total ──
    cur.execute("SELECT COUNT(*) FROM ocr_lines")
    result["ocr_rows_total"] = cur.fetchone()[0]

    # ── Empty OCR rows (text is NULL or empty string) ──
    cur.execute("SELECT COUNT(*) FROM ocr_lines WHERE text IS NULL OR TRIM(text) = ''")
    result["ocr_rows_empty"] = cur.fetchone()[0]

    # ── Low-confidence rows ──
    threshold = result["low_confidence_threshold"]
    cur.execute("SELECT COUNT(*) FROM ocr_lines WHERE confidence IS NOT NULL AND confidence < ?", (threshold,))
    result["ocr_rows_low_confidence"] = cur.fetchone()[0]

    # ── Top sample low-confidence rows ──
    cur.execute("""
        SELECT frame_id, text, confidence, bbox_x1, bbox_y1, bbox_x2, bbox_y2
        FROM ocr_lines
        WHERE confidence IS NOT NULL AND confidence < ?
        ORDER BY confidence ASC
        LIMIT ?
    """, (threshold, sample_limit))
    for row in cur.fetchall():
        result["top_low_confidence"].append({
            "frame_id": row["frame_id"],
            "text": (row["text"] or "")[:80],
            "confidence": row["confidence"],
            "bbox": [row["bbox_x1"], row["bbox_y1"], row["bbox_x2"], row["bbox_y2"]],
        })

    conn.close()
    return result


def print_report(r: dict, out_path: Path = None):
    """Print report to stdout and optionally write markdown."""
    lines = []

    def p(s=""):
        print(s)
        lines.append(s)

    p("=" * 80)
    p("  Cozmio OCR Pipeline 审计报告")
    p(f"  数据库: {r['db_path']}")
    if r["db_mtime"]:
        p(f"  数据库修改时间: {r['db_mtime']}")
    p("=" * 80)

    if not r["db_exists"]:
        p("\n[ERROR] 数据库不存在")
        if out_path:
            out_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        return

    # ── Backend ──
    backend = r["backend"]
    if backend:
        p("\n## OCR 后端")
        if "backend_id" in backend:
            p(f"  backend_id: {backend['backend_id']}")
        if "selected_candidate_id" in backend:
            p(f"  selected_candidate: {backend['selected_candidate_id']}")
        if "device" in backend:
            p(f"  device: {backend['device']}")
        if "device_policy" in backend:
            p(f"  device_policy: {backend['device_policy']}")
        if "overall_status" in backend:
            p(f"  overall_status: {backend['overall_status']}")
        if "det_limit_side_len" in backend:
            p(f"  det_limit_side_len: {backend['det_limit_side_len']}")

        # ── Config overrides ──
        has_config = any(k.startswith("config_") for k in backend)
        if has_config:
            p(f"\n### 配置文件 (config.json)")
            if "config_file" in backend:
                p(f"  config_file: {backend['config_file']}")
            if "config_backend_id" in backend:
                p(f"  backend_id: {backend['config_backend_id']}")
            if "config_device" in backend:
                p(f"  device: {backend['config_device']}")
            if "config_det_limit_side_len" in backend:
                p(f"  det_limit_side_len: {backend['config_det_limit_side_len']}")
            if "config_confidence_floor" in backend:
                p(f"  confidence_floor_for_world: {backend['config_confidence_floor']}")

    # ── Frame Summary ──
    p(f"\n## 帧统计")
    p(f"  frames_total: {r['frames_total']}")
    p(f"  frames_with_ocr_lines: {r['frames_with_ocr_lines']}")

    p(f"\n### 按 ocr_status 分布")
    p(f"  {'status':<15} {'count':>8}")
    p(f"  {'-'*25}")
    for status, count in r["frames_by_ocr_status"].items():
        p(f"  {status:<15} {count:>8}")

    # ── Status anomalies ──
    p(f"\n### 特殊状态计数")
    p(f"  duplicate: {r['duplicate_status_count']}")
    p(f"  skipped: {r['skipped_status_count']}")
    p(f"  inherited: {r['inherited_status_count']}")

    # ── Done without OCR lines ──
    done_wo = r["done_without_ocr_lines"]
    p(f"\n### done 状态但无 OCR 行")
    p(f"  done_without_ocr_lines: {done_wo}")
    if done_wo > 0 and r["inherited_status_count"] == 0:
        p("  [WARNING] 存在 done 状态但无 OCR 行的帧，且无 inherited 状态")
        p("  这可能表示 duplicate 帧被错误标记为 done")

    # ── OCR Lines ──
    p(f"\n## OCR 行统计")
    p(f"  ocr_rows_total: {r['ocr_rows_total']}")
    p(f"  ocr_rows_empty: {r['ocr_rows_empty']}")
    p(f"  ocr_rows_low_confidence (< {r['low_confidence_threshold']}): {r['ocr_rows_low_confidence']}")

    # ── Low-confidence samples ──
    samples = r["top_low_confidence"]
    if samples:
        p(f"\n## 低置信度样本 (top {len(samples)})")
        p(f"  {'frame_id':<20} {'confidence':>10} {'text'}")
        p(f"  {'-'*80}")
        for s in samples:
            text_preview = s["text"][:50] + "..." if len(s["text"]) > 50 else s["text"]
            p(f"  {s['frame_id']:<20} {s['confidence']:>10.3f} {text_preview}")
    else:
        p(f"\n## 低置信度样本: 无")

    p("")

    if out_path:
        out_path.parent.mkdir(parents=True, exist_ok=True)
        out_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
        print(f"\n报告已写入: {out_path}")


def main():
    args = parse_args()
    data_root = args.data_root.resolve()
    db_path = data_root / "screen_memory" / "screen_memory.db"

    if not db_path.exists():
        if args.allow_missing:
            print(f"数据库不存在: {db_path}")
            print("--allow-missing 已指定，正常退出")
            sys.exit(0)
        else:
            print(f"[ERROR] 数据库不存在: {db_path}", file=sys.stderr)
            sys.exit(1)

    result = run_audit(data_root, args.sample_limit)
    print_report(result, args.out)

    # Exit non-zero if done_without_ocr_lines > 0 and no inherited status
    if result["done_without_ocr_lines"] > 0 and result["inherited_status_count"] == 0:
        print(f"\n[FAIL] done_without_ocr_lines={result['done_without_ocr_lines']} 且无 inherited 状态", file=sys.stderr)
        sys.exit(2)


if __name__ == "__main__":
    main()
