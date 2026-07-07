import { FastifyInstance } from "fastify";
import { authRoutes } from "./auth.js";
import { tasksRoutes } from "./tasks.js";
import { publicApplicationsRoutes } from "./applications.js";
import { publicDownloadsRoutes } from "./downloads.js";
import { publicUpdatesRoutes } from "./updates.js";
import { publicWaitlistRoutes } from "./waitlist.js";
import { publicCmsRoutes } from "./cms-public.js";
import { publicInterestRoutes } from "./interest.js";
import { publicAgentsRoutes } from "./agents.js";
import { agentMatchRoutes } from "./agent-matches.js";

export async function registerRoutes(app: FastifyInstance) {
  app.register(authRoutes, { prefix: "/api/auth" });
  app.register(tasksRoutes, { prefix: "/api/tasks" });
  app.register(agentMatchRoutes, { prefix: "/api/agent-matches" });
  // Public routes
  app.register(publicApplicationsRoutes, { prefix: "/api" });
  app.register(publicDownloadsRoutes, { prefix: "/api" });
  app.register(publicUpdatesRoutes, { prefix: "/api" });
  app.register(publicWaitlistRoutes, { prefix: "/api" });
  app.register(publicCmsRoutes, { prefix: "/api/cms" });
  app.register(publicInterestRoutes, { prefix: "/api" });
  app.register(publicAgentsRoutes, { prefix: "/api" });
}
