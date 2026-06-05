import { buildApp } from "./app.js";
import { AppError } from "./lib/errors.js";
import { registerRoutes } from "./routes/index.js";
import { registerAdminRoutes } from "./routes/admin/index.js";
async function main() {
    // Interest module env check
    const REQUIRED_ENV = ["INTEREST_IP_SALT", "INTEREST_OWNER_EMAIL", "ADMIN_CRON_TOKEN"];
    for (const k of REQUIRED_ENV) {
        if (!process.env[k]) {
            console.warn(`[interest] ${k} not set — interest module degraded`);
        }
    }
    const app = await buildApp();
    app.get("/health", async () => ({ ok: true }));
    // Register routes
    await registerRoutes(app);
    await app.register(registerAdminRoutes, { prefix: "/api/admin" });
    // Global error handler
    app.setErrorHandler((error, request, reply) => {
        if (error instanceof AppError) {
            return reply.status(error.status).send({ ok: false, error: { code: error.code, message: error.message } });
        }
        request.log.error(error);
        return reply.status(500).send({ ok: false, error: { code: "INTERNAL_ERROR", message: "Internal server error" } });
    });
    const port = Number(process.env.PORT) || 3001;
    await app.listen({ port, host: "0.0.0.0" });
    console.log(`Server listening on port ${port}`);
}
main().catch((err) => {
    console.error("Failed to start server:", err);
    process.exit(1);
});
//# sourceMappingURL=index.js.map