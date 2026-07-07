"""Repair script for OCR status misreporting in screen_memory.db.

Fixes frames where ocr_status = 'done' but no OCR rows exist in ocr_lines.
These are duplicate frames that were incorrectly marked as 'done' before RP-2.

Exit codes:
  0 = success (frames repaired or dry-run completed)
  1 = database missing
  2 = no frames to repair (already clean)
"""

import argparse
import os
import shutil
import sqlite3
import sys
from datetime import datetime, timezone
from pathlib import Path


def parse_args():
    p = argparse.ArgumentParser(
        description="Repair OCR status misreporting in screen_memory.db"
    )
    default_root = os.environ.get("LOCALAPPDATA", "")
    p.add_argument(
        "--data-root",
        type=Path,
        default=Path(default_root) / "cozmio" if default_root else Path("."),
        help="Root data directory (default: %%LOCALAPPDATA%%/cozmio)",
    )

    mode = p.add_mutually_exclusive_group(required=True)
    mode.add_argument(
        "--dry-run",
        action="store_true",
        help="Show what would be changed without making changes",
    )
    mode.add_argument(
        "--apply",
        action="store_true",
        help="Apply the repair changes to the database",
    )

    p.add_argument(
        "--out",
        type=Path,
        default=None,
        help="Write markdown output to this path",
    )
    p.add_argument(
        "--sample-limit",
        type=int,
        default=20,
        help="Number of sample frame_ids to show (default: 20)",
    )
    return p.parse_args()


def find_repairable_frames(conn) -> tuple:
    """Find frames with ocr_status='done' but no OCR lines.

    Returns:
        tuple: (count, sample_frame_ids)
    """
    cur = conn.cursor()

    # Count affected frames
    cur.execute("""
        SELECT COUNT(*) FROM frames f
        WHERE f.ocr_status = 'done'
        AND NOT EXISTS (SELECT 1 FROM ocr_lines o WHERE o.frame_id = f.frame_id)
    """)
    count = cur.fetchone()[0]

    # Get sample frame_ids
    cur.execute("""
        SELECT f.frame_id, f.timestamp_ms, f.segment_id
        FROM frames f
        WHERE f.ocr_status = 'done'
        AND NOT EXISTS (SELECT 1 FROM ocr_lines o WHERE o.frame_id = f.frame_id)
        LIMIT 20
    """)
    samples = []
    for row in cur.fetchall():
        samples.append({
            "frame_id": row[0],
            "timestamp_ms": row[1],
            "segment_id": row[2],
        })

    return count, samples


def backup_database(db_path: Path) -> Path:
    """Create a backup of the database before applying changes.

    Returns:
        Path: Path to the backup file
    """
    timestamp = datetime.now().strftime("%Y%m%d_%H%M%S")
    backup_path = db_path.parent / f"screen_memory.db.bak.{timestamp}"

    # Use SQLite backup API for consistent backup
    src_conn = sqlite3.connect(str(db_path))
    dst_conn = sqlite3.connect(str(backup_path))
    src_conn.backup(dst_conn)
    src_conn.close()
    dst_conn.close()

    return backup_path


def apply_repair(conn, dry_run: bool = False) -> int:
    """Apply the repair to change ocr_status from 'done' to 'skipped_duplicate'.

    Args:
        conn: Database connection
        dry_run: If True, don't actually make changes

    Returns:
        int: Number of frames that would be/were affected
    """
    cur = conn.cursor()

    # Find frames to repair
    cur.execute("""
        SELECT f.frame_id
        FROM frames f
        WHERE f.ocr_status = 'done'
        AND NOT EXISTS (SELECT 1 FROM ocr_lines o WHERE o.frame_id = f.frame_id)
    """)
    frame_ids = [row[0] for row in cur.fetchall()]

    if not frame_ids:
        return 0

    if not dry_run:
        # Update the status
        cur.executemany(
            "UPDATE frames SET ocr_status = 'skipped_duplicate' WHERE frame_id = ?",
            [(fid,) for fid in frame_ids]
        )
        conn.commit()

    return len(frame_ids)


def generate_report(
    data_root: Path,
    db_path: Path,
    dry_run: bool,
    affected_count: int,
    samples: list,
    backup_path: Path = None,
    sample_limit: int = 20,
) -> str:
    """Generate markdown report of the repair operation."""
    lines = []
    timestamp = datetime.now(timezone.utc).isoformat()

    lines.append("# OCR Status Repair Report")
    lines.append("")
    lines.append(f"**Timestamp:** {timestamp}")
    lines.append(f"**Mode:** {'DRY-RUN' if dry_run else 'APPLY'}")
    lines.append(f"**Database:** `{db_path}`")
    lines.append("")
    lines.append("## Problem")
    lines.append("")
    lines.append(
        "Frames with `ocr_status = 'done'` but no corresponding rows in `ocr_lines` table. "
        "These are duplicate frames that were incorrectly marked as 'done' before RP-2 fixed the runner."
    )
    lines.append("")

    lines.append("## Findings")
    lines.append("")
    lines.append(f"- **Affected frames:** {affected_count:,}")
    lines.append(f"- **Target status:** `skipped_duplicate`")
    lines.append("")

    if affected_count > 0 and samples:
        lines.append("## Sample Affected Frames")
        lines.append("")
        lines.append("| frame_id | timestamp_ms | segment_id |")
        lines.append("|----------|--------------|------------|")
        for s in samples[:sample_limit]:
            lines.append(
                f"| `{s['frame_id']}` | {s['timestamp_ms']} | `{s['segment_id']}` |"
            )
        lines.append("")

    if dry_run:
        lines.append("## Action Taken")
        lines.append("")
        lines.append("DRY-RUN mode: No changes were made to the database.")
        lines.append("")
        lines.append("To apply the repair, run:")
        lines.append("```bash")
        lines.append(
            f"python scripts/repair_ocr_status.py --data-root \"{data_root}\" --apply"
        )
        lines.append("```")
    else:
        lines.append("## Action Taken")
        lines.append("")
        if affected_count > 0:
            lines.append(f"- **Frames updated:** {affected_count:,}")
            lines.append(f"- **New status:** `skipped_duplicate`")
            if backup_path:
                lines.append(f"- **Database backup:** `{backup_path}`")
            lines.append("")
            lines.append("The repair has been applied successfully.")
        else:
            lines.append("No frames needed repair - database is already clean.")
        lines.append("")
        lines.append("## Verification")
        lines.append("")
        lines.append("Run the audit script to verify the repair:")
        lines.append("```bash")
        lines.append(
            f"python scripts/audit_ocr.py --data-root \"{data_root}\""
        )
        lines.append("```")
        lines.append("")
        lines.append("The `done_without_ocr_lines` count should now be 0.")

    lines.append("")
    return "\n".join(lines)


def main():
    args = parse_args()
    data_root = args.data_root.resolve()
    db_path = data_root / "screen_memory" / "screen_memory.db"

    # Check database exists
    if not db_path.exists():
        print(f"[ERROR] 数据库不存在: {db_path}", file=sys.stderr)
        sys.exit(1)

    # Connect to database
    conn = sqlite3.connect(str(db_path))

    # Find affected frames
    affected_count, samples = find_repairable_frames(conn)

    # Check if there's anything to repair
    if affected_count == 0:
        print("数据库已经是干净的 - 没有需要修复的帧")
        conn.close()
        sys.exit(2)

    # Generate report
    backup_path = None
    if args.apply:
        # Backup database before making changes
        backup_path = backup_database(db_path)
        print(f"数据库备份已创建: {backup_path}")

        # Apply the repair
        repaired_count = apply_repair(conn, dry_run=False)
        print(f"已修复 {repaired_count:,} 个帧的 ocr_status")
    else:
        # Dry-run mode
        print(f"[DRY-RUN] 将修复 {affected_count:,} 个帧的 ocr_status")
        print(f"样本帧 (前 {args.sample_limit} 个):")
        for s in samples[:args.sample_limit]:
            print(f"  {s['frame_id']} (timestamp: {s['timestamp_ms']})")

    # Generate and output report
    report = generate_report(
        data_root=data_root,
        db_path=db_path,
        dry_run=args.dry_run,
        affected_count=affected_count,
        samples=samples,
        backup_path=backup_path,
        sample_limit=args.sample_limit,
    )

    # Print to stdout
    print("\n" + "=" * 80)
    print(report)

    # Write to file if --out specified
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(report, encoding="utf-8")
        print(f"\n报告已写入: {args.out}")

    conn.close()
    sys.exit(0)


if __name__ == "__main__":
    main()
