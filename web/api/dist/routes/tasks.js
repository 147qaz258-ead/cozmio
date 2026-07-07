import { eq, desc, and, sql } from "drizzle-orm";
import { db } from "../db/index.js";
import { agentMatchCandidates, agentMatchRuns, agentProfiles, tasks, taskEvents } from "../db/schema.js";
import { validateSession } from "../services/session.js";
import { runCloudTask } from "../services/executor.js";
import { ok, error, paginated } from "../lib/response.js";
import { nanoid } from "nanoid";
export async function tasksRoutes(app) {
    // Auth middleware inline
    async function authMiddleware(request, reply) {
        const token = request.cookies.session_token;
        if (!token) {
            return reply.status(401).send({ ok: false, error: { code: "UNAUTHORIZED", message: "Not authenticated" } });
        }
        const user = await validateSession(token);
        if (!user) {
            return reply.status(401).send({ ok: false, error: { code: "UNAUTHORIZED", message: "Session expired" } });
        }
        request.user = user;
    }
    // GET /api/tasks — 任务列表
    app.get("/", { preHandler: [authMiddleware] }, async (request, reply) => {
        const { page = "1", pageSize = "20", status } = request.query;
        const pageNum = Math.max(1, parseInt(String(page)));
        const size = Math.min(100, Math.max(1, parseInt(String(pageSize))));
        const offset = (pageNum - 1) * size;
        const conditions = [eq(tasks.userId, request.user.id)];
        if (status)
            conditions.push(eq(tasks.status, status));
        const [countResult] = await db.select({ count: sql `count(*)` }).from(tasks).where(and(...conditions));
        const total = Number(countResult?.count ?? 0);
        const rows = await db
            .select({
            id: tasks.id,
            title: tasks.title,
            status: tasks.status,
            createdAt: tasks.createdAt,
            updatedAt: tasks.updatedAt,
            resultSummary: tasks.resultSummary,
            errorMessage: tasks.errorMessage,
            shareToken: tasks.shareToken,
        })
            .from(tasks)
            .where(and(...conditions))
            .orderBy(desc(tasks.createdAt))
            .limit(size)
            .offset(offset);
        return paginated(rows, pageNum, size, total);
    });
    // POST /api/tasks — 创建任务
    app.post("/", { preHandler: [authMiddleware] }, async (request, reply) => {
        const { title, prompt, sourceUrl, sourceType } = request.body;
        if (!title || !prompt) {
            return error("VALIDATION_ERROR", "Title and prompt are required", 400);
        }
        const shareToken = nanoid(16);
        const [task] = await db.insert(tasks).values({
            userId: request.user.id,
            email: request.user.email,
            title,
            prompt,
            sourceUrl: sourceUrl || null,
            sourceType: sourceType || "manual",
            status: "submitted",
            shareToken,
        }).returning();
        await db.insert(taskEvents).values({
            taskId: task.id,
            eventType: "created",
            message: "Task submitted",
        });
        // Fire and forget cloud executor for now
        runCloudTask(task.id).catch(console.error);
        return ok({ id: task.id, status: task.status });
    });
    // POST /api/tasks/from-agent-match — create a task from an owned match result.
    app.post("/from-agent-match", { preHandler: [authMiddleware] }, async (request, reply) => {
        const { matchRunId, agentProfileId, candidateId, title } = request.body;
        if (!matchRunId || (!agentProfileId && !candidateId)) {
            return reply.status(400).send({
                ok: false,
                error: { code: "VALIDATION_ERROR", message: "matchRunId and agentProfileId or candidateId are required" },
            });
        }
        const [run] = await db
            .select()
            .from(agentMatchRuns)
            .where(and(eq(agentMatchRuns.id, matchRunId), eq(agentMatchRuns.userId, request.user.id)))
            .limit(1);
        if (!run) {
            return reply.status(403).send({ ok: false, error: { code: "FORBIDDEN", message: "Match run is not available" } });
        }
        const candidateConditions = [eq(agentMatchCandidates.matchRunId, matchRunId)];
        if (candidateId)
            candidateConditions.push(eq(agentMatchCandidates.id, candidateId));
        if (agentProfileId)
            candidateConditions.push(eq(agentMatchCandidates.agentProfileId, agentProfileId));
        const [candidate] = await db
            .select()
            .from(agentMatchCandidates)
            .where(and(...candidateConditions))
            .limit(1);
        if (!candidate || !candidate.agentProfileId) {
            return reply.status(400).send({
                ok: false,
                error: { code: "VALIDATION_ERROR", message: "Selected profile is not part of this match run" },
            });
        }
        const [profile] = await db.select().from(agentProfiles).where(eq(agentProfiles.id, candidate.agentProfileId)).limit(1);
        const shareToken = nanoid(16);
        const safeTitle = title?.trim() || `Agent match: ${profile?.name ?? candidate.agentProfileId}`;
        const [task] = await db
            .insert(tasks)
            .values({
            userId: request.user.id,
            email: request.user.email,
            title: safeTitle,
            prompt: run.requestText,
            sourceType: "agent_match",
            status: "submitted",
            shareToken,
            resultPayload: {
                sourceType: "agent_match",
                matchRunId: run.id,
                agentProfileId: candidate.agentProfileId,
                candidateId: candidate.id,
                providerStatus: run.providerStatus,
                localFallback: run.localFallback,
                candidate: {
                    rank: candidate.rank,
                    score: candidate.score,
                    confidence: candidate.confidence,
                    reasons: candidate.reasons,
                    limits: candidate.limits,
                    nextAction: candidate.nextAction,
                    profileSnapshot: candidate.profileSnapshot,
                },
            },
        })
            .returning();
        await db.insert(taskEvents).values({
            taskId: task.id,
            eventType: "created",
            message: "Task created from an Agent match. No external Agent execution has been started.",
            metadata: {
                matchRunId: run.id,
                agentProfileId: candidate.agentProfileId,
                candidateId: candidate.id,
            },
        });
        return ok({ id: task.id, status: task.status, matchRunId: run.id, agentProfileId: candidate.agentProfileId });
    });
    // GET /api/tasks/:id — 任务详情
    app.get("/:id", async (request, reply) => {
        const { id } = request.params;
        const token = request.cookies.session_token;
        const [task] = await db.select().from(tasks).where(eq(tasks.id, id)).limit(1);
        if (!task)
            return error("NOT_FOUND", "Task not found", 404);
        // 验证访问权限
        if (task.userId) {
            if (token) {
                const user = await validateSession(token);
                if (!user || user.id !== task.userId) {
                    return error("FORBIDDEN", "Access denied", 403);
                }
            }
            else {
                return error("UNAUTHORIZED", "Not authenticated", 401);
            }
        }
        const events = await db.select().from(taskEvents).where(eq(taskEvents.taskId, id)).orderBy(taskEvents.createdAt);
        return ok({ ...task, events });
    });
    // GET /api/tasks/:id/events — 获取任务事件流
    app.get("/:id/events", async (request, reply) => {
        const { id } = request.params;
        const [task] = await db.select().from(tasks).where(eq(tasks.id, id)).limit(1);
        if (!task)
            return error("NOT_FOUND", "Task not found", 404);
        const events = await db.select().from(taskEvents)
            .where(eq(taskEvents.taskId, id))
            .orderBy(taskEvents.createdAt);
        return ok(events);
    });
}
//# sourceMappingURL=tasks.js.map