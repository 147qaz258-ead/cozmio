import sqlite3, sys
db = r"C:\Users\29913\AppData\Local\cozmio\screen_memory\screen_memory.db"
con = sqlite3.connect(db)
cur = con.cursor()

probes = {
    "frames":              ("SELECT COUNT(*) FROM frames", 100),
    "segments":            ("SELECT COUNT(*) FROM segments", 1),
    "window_events":       ("SELECT COUNT(*) FROM window_events", 5),
    "ocr_text":            ("SELECT COUNT(*) FROM ocr_text", 1),
    "frames_ocr_done":     ("SELECT COUNT(*) FROM frames WHERE ocr_status='done'", 1),
    "frames_ocr_failed":   ("SELECT COUNT(*) FROM frames WHERE ocr_status='failed'", 0),
    "frames_ocr_pending":  ("SELECT COUNT(*) FROM frames WHERE ocr_status='pending'", 0),
    "segments_recent":     ("SELECT segment_id, started_at_ms, main_process_name, frame_count FROM segments ORDER BY started_at_ms DESC LIMIT 3", 1),
    "ocr_sample":          ("SELECT text FROM ocr_text LIMIT 3", 1),
}

results = {}
for name, (sql, threshold) in probes.items():
    rows = cur.execute(sql).fetchall()
    if name in ("segments_recent", "ocr_sample"):
        results[name] = rows
    else:
        results[name] = rows[0][0]

print("=== Counts ===")
for k in ["frames", "segments", "window_events", "ocr_text"]:
    print(f"  {k:25} {results[k]:>8}")
print("\n=== OCR breakdown ===")
for k in ["frames_ocr_done", "frames_ocr_failed", "frames_ocr_pending"]:
    print(f"  {k:25} {results[k]:>8}")
print("\n=== Recent segments (top 3) ===")
for row in results["segments_recent"]:
    print(f"  {row}")
print("\n=== Sample OCR text (top 3) ===")
for row in results["ocr_sample"]:
    txt = row[0][:80] if row[0] else ""
    print(f"  {txt!r}")

# Decision matrix
def status(name, val, threshold):
    if isinstance(val, list):
        return "PASS" if len(val) >= threshold else "FAIL"
    return "PASS" if val >= threshold else "FAIL"

verdict = {
    "frames":             status("frames",        results["frames"],       100),
    "segments":           status("segments",      results["segments"],       1),
    "window_events":      status("window_events", results["window_events"],   5),
    "ocr_text":           status("ocr_text",      results["ocr_text"],       1),
    "ocr_done_progress":  status("ocr_done",      results["frames_ocr_done"], 1),
}
print("\n=== Verdict ===")
overall_pass = all(v == "PASS" for v in verdict.values())
for k, v in verdict.items():
    marker = "✓" if v == "PASS" else "✗"
    print(f"  {marker} {k:20} {v}")
print(f"\nOVERALL: {'PASS' if overall_pass else 'FAIL'}")
sys.exit(0 if overall_pass else 1)
