# 用 PowerShell + System.Data.SQLite 探一下 db 内容
# 如果 .NET 没有 SQLite 程序集,fallback 到 cozmio_cli
$db = Join-Path $env:LOCALAPPDATA "cozmio\screen_memory\screen_memory.db"
if (-not (Test-Path $db)) { Write-Error "db missing: $db"; exit 1 }

# fallback: 用 cargo 跑一个临时 inline rust 程序
$rs = @"
use rusqlite::Connection;
fn main() -> rusqlite::Result<()> {
    let db = std::env::args().nth(1).expect("need db path");
    let conn = Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let frame_count: i64 = conn.query_row("SELECT COUNT(*) FROM frames", [], |r| r.get(0))?;
    println!("frames: {}", frame_count);
    let ocr_count: i64 = conn.query_row("SELECT COUNT(*) FROM ocr_text", [], |r| r.get(0))?;
    println!("ocr_text rows: {}", ocr_count);
    let ocr_distinct: i64 = conn.query_row("SELECT COUNT(DISTINCT frame_id) FROM ocr_text", [], |r| r.get(0))?;
    println!("ocr_text distinct frame_id: {}", ocr_distinct);
    println!("---ocr_status histogram:");
    let mut stmt = conn.prepare("SELECT COALESCE(ocr_status, 'NULL') AS s, COUNT(*) FROM frames GROUP BY ocr_status ORDER BY 2 DESC")?;
    let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?;
    for row in rows {
        let (s, c) = row?;
        println!("  {} -> {}", s, c);
    }
    println!("---most recent 5 frames:");
    let mut stmt2 = conn.prepare("SELECT frame_id, timestamp_ms, COALESCE(ocr_status, 'NULL') FROM frames ORDER BY timestamp_ms DESC LIMIT 5")?;
    let rows = stmt2.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, String>(2)?)))?;
    for row in rows {
        let (id, ts, st) = row?;
        println!("  {} ts={} ocr_status={}", id, ts, st);
    }
    Ok(())
}
"@
Write-Host "use cozmio-cli or write a custom rust binary; this script is a recipe scaffold"
