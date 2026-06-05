import { recordClick, getStats } from "../services/interest-store.js";
import { ok } from "../lib/response.js";
export async function publicInterestRoutes(app) {
    // POST /api/interest/click
    app.post("/interest/click", async (request, reply) => {
        const body = request.body || {};
        const email = typeof body.email === "string" ? body.email : undefined;
        const ref = typeof body.ref === "string" ? body.ref : undefined;
        const ip = request.headers["x-forwarded-for"]
            ?.toString()
            .split(",")[0]
            .trim() || request.ip;
        const ua = request.headers["user-agent"] || "";
        if (email && !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(email)) {
            return reply
                .status(400)
                .send({ ok: false, error: { code: "INVALID_EMAIL" } });
        }
        try {
            const result = await recordClick({
                ip,
                ua,
                email: email?.toLowerCase(),
                ref,
            });
            if (result.rateLimited) {
                return reply
                    .status(429)
                    .send({ ok: false, error: { code: "RATE_LIMITED" } });
            }
            if (result.deduped) {
                return reply.send({ ok: true, deduped: true });
            }
            return reply.send({ ok: true });
        }
        catch (e) {
            if (e instanceof Error && e.message === "IP_SALT_MISSING") {
                return reply
                    .status(500)
                    .send({ ok: false, error: { code: "IP_SALT_MISSING" } });
            }
            throw e;
        }
    });
    // GET /api/interest/stats
    app.get("/interest/stats", async (_request, reply) => {
        const stats = await getStats({ includeAdmin: false });
        return reply.send(ok(stats));
    });
}
//# sourceMappingURL=interest.js.map