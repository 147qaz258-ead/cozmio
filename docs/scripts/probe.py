import sqlite3, os
db = os.path.expandvars(r"%LOCALAPPDATA%\cozmio\screen_memory\screen_memory.db")
con = sqlite3.connect(db)
cur = con.cursor()
print("=== table counts ===")
for t in ["frames","segments","window_events","ocr_text","url_visits"]:
    try:
        n = cur.execute(f"SELECT COUNT(*) FROM {t}").fetchone()[0]
        print(f"  {t:20} {n}")
    except Exception as e:
        print(f"  {t:20} ERR {e}")
print()
print("=== frames.ocr_status breakdown ===")
for r in cur.execute("SELECT ocr_status, COUNT(*) FROM frames GROUP BY ocr_status").fetchall():
    print(f"  {r[0]:15} {r[1]}")
print()
print("=== frames last 5 ===")
for r in cur.execute("SELECT frame_id, timestamp_ms, video_path, offset_ms, segment_id, ocr_status, storage_kind FROM frames ORDER BY timestamp_ms DESC LIMIT 5").fetchall():
    print(" ", r)
print()
print("=== distinct storage_kind ===")
for r in cur.execute("SELECT storage_kind, COUNT(*) FROM frames GROUP BY storage_kind").fetchall():
    print(" ", r)
print()
print("=== segments most recent 3 ===")
for r in cur.execute("SELECT segment_id, started_at_ms, ended_at_ms, main_process_name, frame_count FROM segments ORDER BY started_at_ms DESC LIMIT 3").fetchall():
    print(" ", r)
print()
print("=== window_events most recent 3 ===")
for r in cur.execute("SELECT event_id, timestamp_ms, trigger_reason, window_title, process_name FROM window_events ORDER BY timestamp_ms DESC LIMIT 3").fetchall():
    print(" ", r)
print()
print("=== ocr_text count ===")
print(" ", cur.execute("SELECT COUNT(*) FROM ocr_text").fetchone()[0])
