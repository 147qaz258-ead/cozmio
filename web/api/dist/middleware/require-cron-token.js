export async function requireCronToken(request, reply) {
    const token = request.headers["x-cron-token"];
    const expected = process.env.ADMIN_CRON_TOKEN;
    if (!expected) {
        reply
            .status(500)
            .send({ ok: false, error: { code: "CRON_TOKEN_NOT_CONFIGURED" } });
        return;
    }
    if (token !== expected) {
        reply
            .status(401)
            .send({ ok: false, error: { code: "INVALID_CRON_TOKEN" } });
        return;
    }
}
//# sourceMappingURL=require-cron-token.js.map