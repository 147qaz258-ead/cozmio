import { listActiveAgentProfiles, toPublicAgentProfile } from "../services/agent-profiles.js";
export async function publicAgentsRoutes(app) {
    app.get("/agents", async () => {
        const profiles = await listActiveAgentProfiles();
        return { ok: true, data: profiles.map(toPublicAgentProfile) };
    });
}
//# sourceMappingURL=agents.js.map