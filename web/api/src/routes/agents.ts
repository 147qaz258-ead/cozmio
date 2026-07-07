import { FastifyInstance } from "fastify";
import { listActiveAgentProfiles, toPublicAgentProfile } from "../services/agent-profiles.js";

export async function publicAgentsRoutes(app: FastifyInstance) {
  app.get("/agents", async () => {
    const profiles = await listActiveAgentProfiles();
    return { ok: true, data: profiles.map(toPublicAgentProfile) };
  });
}
