import { FastifyInstance } from "fastify";
import {
  getStats,
  listEmails,
  exportCsv,
  recordBurstCheck,
} from "../../services/interest-store.js";
import {
  sendDailyReport,
  sendBurstAlert,
  sendWeeklyReport,
} from "../../services/notify-mail.js";
import { requireAdmin } from "../../middleware/require-admin.js";
import { requireCronToken } from "../../middleware/require-cron-token.js";
import { ok } from "../../lib/response.js";

export async function adminInterestRoutes(app: FastifyInstance) {
  // GET /api/admin/interest/stats
  app.get(
    "/interest/stats",
    { preHandler: [requireAdmin] },
    async (_request, reply) => {
      const stats = await getStats({ includeAdmin: true });
      return reply.send(ok(stats));
    },
  );

  // GET /api/admin/interest/list
  app.get(
    "/interest/list",
    { preHandler: [requireAdmin] },
    async (request, reply) => {
      const query = request.query as Record<string, string>;
      const limit = Math.max(1, Math.min(200, Number(query.limit) || 50));
      const offset = Math.max(0, Number(query.offset) || 0);
      const rows = await listEmails({ limit, offset });
      return reply.send(ok({ rows }));
    },
  );

  // GET /api/admin/interest/export.csv
  app.get(
    "/interest/export.csv",
    { preHandler: [requireAdmin] },
    async (_request, reply) => {
      const csv = await exportCsv();
      reply.header("content-type", "text/csv");
      reply.header(
        "content-disposition",
        `attachment; filename=interest-${Date.now()}.csv`,
      );
      return reply.send(csv);
    },
  );

  // POST /api/admin/interest/cron/daily
  app.post(
    "/interest/cron/daily",
    { preHandler: [requireCronToken] },
    async (_request, reply) => {
      const result = await sendDailyReport();
      return reply.send(result);
    },
  );

  // POST /api/admin/interest/cron/burst
  app.post(
    "/interest/cron/burst",
    { preHandler: [requireCronToken] },
    async (_request, reply) => {
      const { thisHour } = await recordBurstCheck();
      if (thisHour >= 50) {
        const result = await sendBurstAlert(thisHour);
        return reply.send(result);
      }
      return reply.send({ ok: true, skipped: true, thisHour });
    },
  );

  // POST /api/admin/interest/cron/weekly
  app.post(
    "/interest/cron/weekly",
    { preHandler: [requireCronToken] },
    async (_request, reply) => {
      const result = await sendWeeklyReport();
      return reply.send(result);
    },
  );
}
