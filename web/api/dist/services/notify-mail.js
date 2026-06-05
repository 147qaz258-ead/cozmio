import { Resend } from "resend";
import { getStats } from "./interest-store.js";
const resend = new Resend(process.env.RESEND_API_KEY || "re_dummy_local_dev");
const FROM = process.env.RESEND_FROM || "Cozmio <onboarding@resend.dev>";
const TO = process.env.INTEREST_OWNER_EMAIL || "";
export async function sendDailyReport() {
    if (!TO)
        return { ok: false, error: "INTEREST_OWNER_EMAIL not set" };
    try {
        const stats = await getStats({ includeAdmin: true });
        const html = `
      <h2>[Cozmio Interest] 每日报告</h2>
      <p>累计点击: ${stats.total}</p>
      <p>累计邮箱: ${stats.with_email}</p>
      <p>今日点击: ${stats.today_total}</p>
      <p>今日新增邮箱: ${stats.today_email}</p>
      <p>最近24h点击: ${stats.last24h_total ?? "—"}</p>
    `;
        await resend.emails.send({
            from: FROM,
            to: TO,
            subject: `[Cozmio Interest] 每日报告 — ${new Date().toISOString().slice(0, 10)}`,
            html,
        });
        return { ok: true };
    }
    catch (e) {
        const msg = e instanceof Error ? e.message : String(e);
        if (msg.includes("401") || msg.includes("Unauthorized"))
            return { ok: false, error: "resend_unauthorized" };
        if (msg.includes("429") || msg.includes("Rate"))
            return { ok: false, error: "resend_rate_limit" };
        return { ok: false, error: msg };
    }
}
export async function sendBurstAlert(thisHour) {
    if (!TO)
        return { ok: false, error: "INTEREST_OWNER_EMAIL not set" };
    try {
        const html = `<h2>[Cozmio Interest] 突发流量警报</h2><p>当前小时点击数: ${thisHour}，超过阈值 50</p>`;
        await resend.emails.send({
            from: FROM,
            to: TO,
            subject: `[Cozmio Interest] 突发流量警报 — ${thisHour} clicks/hour`,
            html,
        });
        return { ok: true };
    }
    catch (e) {
        const msg = e instanceof Error ? e.message : String(e);
        if (msg.includes("401"))
            return { ok: false, error: "resend_unauthorized" };
        if (msg.includes("429"))
            return { ok: false, error: "resend_rate_limit" };
        return { ok: false, error: msg };
    }
}
export async function sendWeeklyReport() {
    if (!TO)
        return { ok: false, error: "INTEREST_OWNER_EMAIL not set" };
    try {
        const stats = await getStats({ includeAdmin: true });
        const trendRows = (stats.trend7d || [])
            .map((d) => `<tr><td>${d.date}</td><td>${d.clicks}</td><td>${d.emails}</td></tr>`)
            .join("");
        const html = `
      <h2>[Cozmio Interest] 周报</h2>
      <p>累计点击: ${stats.total} | 累计邮箱: ${stats.with_email}</p>
      <table border="1" cellpadding="4"><tr><th>日期</th><th>点击</th><th>邮箱</th></tr>${trendRows}</table>
    `;
        await resend.emails.send({
            from: FROM,
            to: TO,
            subject: `[Cozmio Interest] 周报 — ${new Date().toISOString().slice(0, 10)}`,
            html,
        });
        return { ok: true };
    }
    catch (e) {
        const msg = e instanceof Error ? e.message : String(e);
        if (msg.includes("401"))
            return { ok: false, error: "resend_unauthorized" };
        if (msg.includes("429"))
            return { ok: false, error: "resend_rate_limit" };
        return { ok: false, error: msg };
    }
}
export async function sendTestMail() {
    if (!TO)
        return { ok: false, error: "INTEREST_OWNER_EMAIL not set" };
    try {
        await resend.emails.send({
            from: FROM,
            to: TO,
            subject: "[Cozmio Interest] 测试邮件",
            html: "<p>Interest 模块测试邮件，收到即表示配置正确。</p>",
        });
        return { ok: true };
    }
    catch (e) {
        const msg = e instanceof Error ? e.message : String(e);
        return { ok: false, error: msg };
    }
}
//# sourceMappingURL=notify-mail.js.map