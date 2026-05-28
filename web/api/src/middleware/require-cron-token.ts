import { FastifyRequest, FastifyReply } from "fastify";

export async function requireCronToken(
  request: FastifyRequest,
  reply: FastifyReply,
): Promise<void> {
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
