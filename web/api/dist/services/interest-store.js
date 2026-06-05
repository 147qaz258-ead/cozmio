import { promises as fs } from "fs";
import path from "path";
import lockfile from "proper-lockfile";
import crypto from "crypto";
const JSONL_PATH = process.env.INTEREST_JSONL_PATH || "/var/lib/cozmio-api/interest.jsonl";
const IP_SALT = process.env.INTEREST_IP_SALT || "";
const IP_LIMIT_24H = 3;
// Memory cache: 30s stats cache + 24h IP counter
const ipCounter = new Map();
let statsCache = null;
export function hashIp(ip) {
    return crypto
        .createHash("sha256")
        .update(ip + IP_SALT)
        .digest("hex")
        .slice(0, 16);
}
export async function recordClick(input) {
    if (!IP_SALT)
        throw new Error("IP_SALT_MISSING");
    const ipHash = hashIp(input.ip);
    // 1. IP rate limit: clear entries older than 24h, check if >= 3
    const now = Date.now();
    const cutoff = now - 24 * 60 * 60 * 1000;
    const existing = ipCounter.get(ipHash) || [];
    const recent = existing.filter((ts) => ts > cutoff);
    ipCounter.set(ipHash, recent);
    if (recent.length >= IP_LIMIT_24H) {
        return { ok: false, rateLimited: true };
    }
    // 2. Email dedup: if email provided, scan jsonl for same email (case-insensitive)
    if (input.email) {
        try {
            const data = await fs.readFile(JSONL_PATH, "utf-8");
            const lines = data
                .trim()
                .split("\n")
                .filter(Boolean);
            for (const line of lines) {
                try {
                    const row = JSON.parse(line);
                    if (row.email &&
                        row.email.toLowerCase() === input.email.toLowerCase()) {
                        return { ok: true, deduped: true };
                    }
                }
                catch {
                    // Malformed line, skip
                }
            }
        }
        catch {
            // File doesn't exist yet, no dedup needed
        }
    }
    // 3. Write to jsonl with proper-lockfile
    const dir = path.dirname(JSONL_PATH);
    try {
        await fs.mkdir(dir, { recursive: true });
    }
    catch {
        // Directory may already exist
    }
    // Ensure file exists for locking
    try {
        await fs.access(JSONL_PATH);
    }
    catch {
        await fs.writeFile(JSONL_PATH, "");
    }
    let release = null;
    let retries = 3;
    while (retries > 0) {
        try {
            release = await lockfile.lock(JSONL_PATH, {
                retries: { retries: 3, minTimeout: 100, maxTimeout: 500 },
            });
            break;
        }
        catch (e) {
            retries--;
            if (retries === 0)
                throw e;
        }
    }
    try {
        const row = {
            ts: now,
            ip_hash: ipHash,
            ua: input.ua,
            ...(input.email ? { email: input.email.toLowerCase() } : {}),
            ...(input.ref ? { ref: input.ref } : {}),
        };
        await fs.appendFile(JSONL_PATH, JSON.stringify(row) + "\n");
    }
    finally {
        if (release)
            await release();
    }
    // 5. Update ip counter
    recent.push(now);
    ipCounter.set(ipHash, recent);
    // 6. Invalidate stats cache
    statsCache = null;
    return { ok: true };
}
export async function getStats(opts = {}) {
    const now = Date.now();
    if (statsCache && statsCache.expiresAt > now) {
        const v = statsCache.value;
        if (!opts.includeAdmin) {
            return {
                total: v.total,
                with_email: v.with_email,
                today_total: v.today_total,
                today_email: v.today_email,
            };
        }
        return v;
    }
    let data;
    try {
        data = await fs.readFile(JSONL_PATH, "utf-8");
    }
    catch {
        const empty = {
            total: 0,
            with_email: 0,
            today_total: 0,
            today_email: 0,
        };
        if (opts.includeAdmin) {
            empty.last24h_total = 0;
            empty.trend7d = [];
        }
        statsCache = { value: empty, expiresAt: now + 30000 };
        return empty;
    }
    const lines = data
        .trim()
        .split("\n")
        .filter(Boolean);
    const rows = [];
    for (const line of lines) {
        try {
            rows.push(JSON.parse(line));
        }
        catch {
            // Malformed line, skip
        }
    }
    const todayStart = new Date();
    todayStart.setHours(0, 0, 0, 0);
    const todayMs = todayStart.getTime();
    const cutoff24h = now - 24 * 60 * 60 * 1000;
    const total = rows.length;
    const with_email = rows.filter((r) => r.email).length;
    const today_total = rows.filter((r) => r.ts >= todayMs).length;
    const today_email = rows.filter((r) => r.ts >= todayMs && r.email).length;
    const result = { total, with_email, today_total, today_email };
    if (opts.includeAdmin) {
        result.last24h_total = rows.filter((r) => r.ts >= cutoff24h).length;
        // 7-day trend
        const trend7d = [];
        for (let i = 6; i >= 0; i--) {
            const d = new Date(now - i * 24 * 60 * 60 * 1000);
            const dateStr = d.toISOString().slice(0, 10);
            const dayStart = new Date(d);
            dayStart.setHours(0, 0, 0, 0);
            const dayEnd = dayStart.getTime() + 24 * 60 * 60 * 1000;
            const dayRows = rows.filter((r) => r.ts >= dayStart.getTime() && r.ts < dayEnd);
            trend7d.push({
                date: dateStr,
                clicks: dayRows.length,
                emails: dayRows.filter((r) => r.email).length,
            });
        }
        result.trend7d = trend7d;
    }
    statsCache = { value: result, expiresAt: now + 30000 };
    if (!opts.includeAdmin) {
        return { total, with_email, today_total, today_email };
    }
    return result;
}
export async function listEmails(opts) {
    let data;
    try {
        data = await fs.readFile(JSONL_PATH, "utf-8");
    }
    catch {
        return [];
    }
    const lines = data
        .trim()
        .split("\n")
        .filter(Boolean);
    const rows = [];
    for (const line of lines) {
        try {
            rows.push(JSON.parse(line));
        }
        catch {
            // Malformed line, skip
        }
    }
    return rows.reverse().slice(opts.offset, opts.offset + opts.limit);
}
export async function exportCsv() {
    let data;
    try {
        data = await fs.readFile(JSONL_PATH, "utf-8");
    }
    catch {
        return "ts,email,ip_hash,ua,ref\n";
    }
    const lines = data
        .trim()
        .split("\n")
        .filter(Boolean);
    const header = "ts,email,ip_hash,ua,ref";
    const csvRows = lines
        .map((line) => {
        try {
            const r = JSON.parse(line);
            return [
                r.ts,
                r.email || "",
                r.ip_hash,
                `"${(r.ua || "").replace(/"/g, '""')}"`,
                r.ref || "",
            ].join(",");
        }
        catch {
            return "";
        }
    })
        .filter(Boolean);
    return header + "\n" + csvRows.join("\n");
}
export async function recordBurstCheck() {
    let data;
    try {
        data = await fs.readFile(JSONL_PATH, "utf-8");
    }
    catch {
        return { thisHour: 0, threshold: 50 };
    }
    const now = new Date();
    const hourStart = new Date(now);
    hourStart.setMinutes(0, 0, 0);
    const hourMs = hourStart.getTime();
    const lines = data
        .trim()
        .split("\n")
        .filter(Boolean);
    let count = 0;
    for (const line of lines) {
        try {
            const r = JSON.parse(line);
            if (r.ts >= hourMs)
                count++;
        }
        catch {
            // Malformed line, skip
        }
    }
    return { thisHour: count, threshold: 50 };
}
//# sourceMappingURL=interest-store.js.map