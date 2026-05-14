import sqlite3
import json

db_path = r'C:\Users\29913\AppData\Local\cozmio\cozmio-ledger.sqlite'
conn = sqlite3.connect(db_path)
cur = conn.cursor()

# Get events around the 502 error
cur.execute('SELECT * FROM ledger_events WHERE timestamp >= 1777520920 AND timestamp <= 1777522000 ORDER BY timestamp')
rows = cur.fetchall()

with open('502_driving_process.json', 'w', encoding='utf-8') as f:
    json.dump(rows, f, indent=2, ensure_ascii=False)

conn.close()
