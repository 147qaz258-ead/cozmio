import sqlite3
import json

db_path = r'C:\Users\29913\AppData\Local\cozmio\cozmio-ledger.sqlite'
conn = sqlite3.connect(db_path)
cur = conn.cursor()

# Get all unique event types
cur.execute('SELECT DISTINCT event_type FROM ledger_events')
event_types = [r[0] for r in cur.fetchall()]
print(f"Event types: {event_types}")

# Find 502 records and their timestamps
cur.execute('SELECT event_id, timestamp, window_title, raw_text FROM ledger_events WHERE raw_text LIKE "%502%"')
err_rows = cur.fetchall()

# Find any "proposal" or "dispatch" events near the 502 errors
if err_rows:
    first_err_ts = err_rows[0][1]
    print(f"First 502 error at: {first_err_ts}")
    # Get all events within 1 hour after the first error
    cur.execute('SELECT * FROM ledger_events WHERE timestamp >= ? AND timestamp <= ? ORDER BY timestamp', (first_err_ts, first_err_ts + 3600))
    nearby_events = cur.fetchall()
else:
    nearby_events = []

with open('ledger_analysis.json', 'w', encoding='utf-8') as f:
    json.dump({"event_types": event_types, "err_rows": err_rows, "nearby_events": nearby_events}, f, indent=2, ensure_ascii=False)

conn.close()
