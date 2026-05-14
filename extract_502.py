import sqlite3
import json

db_path = r'C:\Users\29913\AppData\Local\cozmio\cozmio-ledger.sqlite'
conn = sqlite3.connect(db_path)
cur = conn.cursor()

# Find the 502 records
cur.execute('SELECT * FROM ledger_events WHERE raw_text LIKE "%502%" OR metadata_json LIKE "%502%"')
rows = cur.fetchall()

# Get the trace_id of the first 502 record to see the context
if rows:
    trace_id = rows[0][1]
    print(f"Found trace_id: {trace_id}")
    cur.execute('SELECT * FROM ledger_events WHERE trace_id = ? ORDER BY timestamp', (trace_id,))
    context_rows = cur.fetchall()
else:
    context_rows = []

with open('502_context.json', 'w', encoding='utf-8') as f:
    json.dump({"502_rows": rows, "context_rows": context_rows}, f, indent=2, ensure_ascii=False)

conn.close()
