import { createHash, randomBytes } from "node:crypto";
import { and, desc, eq } from "drizzle-orm";
import { db } from "../db/index.js";
import { agentMatchCandidates, agentMatchRuns } from "../db/schema.js";
import { requireAuth } from "../middleware/require-auth.js";
import { listActiveAgentProfiles, starterAgentProfiles, toPublicAgentProfile } from "../services/agent-profiles.js";
import { createLocalMatch } from "../services/agent-matcher/local.js";
import { matchAgents } from "../services/agent-matcher/index.js";
const PREVIEW_RATE_WINDOW_MS = 60_000;
const PREVIEW_RATE_LIMIT = 12;
const CLAIM_TTL_MS = 30 * 60 * 1000;
const MAX_REQUEST_LENGTH = 2000;
const MIN_REQUEST_LENGTH = 8;
const previewRateBuckets = new Map();
function sendError(reply, status, code, message, extra) {
    return reply.status(status).send({ ok: false, error: { code, message, ...extra } });
}
function readBody(request) {
    return typeof request.body === "object" && request.body !== null && !Array.isArray(request.body)
        ? request.body
        : {};
}
function readString(value) {
    return typeof value === "string" && value.trim().length > 0 ? value.trim() : undefined;
}
function normalizeMatchRequest(body) {
    const requestText = readString(body.request) ?? readString(body.requestText);
    if (!requestText || requestText.length < MIN_REQUEST_LENGTH) {
        return { ok: false, error: "Request must be at least 8 characters long" };
    }
    if (requestText.length > MAX_REQUEST_LENGTH) {
        return { ok: false, error: `Request must be ${MAX_REQUEST_LENGTH} characters or shorter` };
    }
    return {
        ok: true,
        requestText,
        source: (readString(body.source) ?? "unknown").slice(0, 64),
        locale: (readString(body.locale) ?? "zh-CN").slice(0, 32),
    };
}
function claimTokenHash(token) {
    return createHash("sha256").update(token).digest("hex");
}
function createClaimToken() {
    const token = randomBytes(32).toString("base64url");
    return { token, hash: claimTokenHash(token) };
}
function checkPreviewRate(request) {
    const forwarded = request.headers["x-forwarded-for"];
    const key = Array.isArray(forwarded) ? forwarded[0] : forwarded?.split(",")[0]?.trim() || request.ip || "unknown";
    const now = Date.now();
    const bucket = previewRateBuckets.get(key);
    if (!bucket || bucket.resetAt <= now) {
        previewRateBuckets.set(key, { count: 1, resetAt: now + PREVIEW_RATE_WINDOW_MS });
        return true;
    }
    if (bucket.count >= PREVIEW_RATE_LIMIT)
        return false;
    bucket.count += 1;
    return true;
}
function candidateProfileSnapshot(candidate) {
    return {
        profile: toPublicAgentProfile(candidate.profile),
        match: {
            rank: candidate.rank,
            score: candidate.score,
            confidence: candidate.confidence,
            reasons: candidate.reasons,
            bestFor: candidate.bestFor,
            limits: candidate.limits,
            nextAction: candidate.nextAction,
        },
    };
}
function previewPayload(result) {
    const top = result.candidates[0];
    const topAgent = top
        ? {
            id: top.profile.id,
            slug: top.profile.slug,
            name: top.profile.name,
            reason: top.reasons[0] ?? "Matched from the supplied profile summaries.",
        }
        : null;
    return {
        candidateCount: result.candidates.length,
        lockedCount: Math.max(0, result.candidates.length - 1),
        providerStatus: result.providerStatus,
        localFallback: result.localFallback,
        fallbackReason: result.fallbackReason,
        providerDiagnostics: result.providerDiagnostics ?? [],
        candidates: topAgent ? [topAgent] : [],
        topAgent,
    };
}
function starterProfilesAsRuntimeProfiles() {
    const now = new Date();
    return starterAgentProfiles.map((profile, index) => ({
        id: `00000000-0000-4000-8000-${String(index + 1).padStart(12, "0")}`,
        slug: String(profile.slug),
        name: String(profile.name),
        summary: String(profile.summary),
        category: String(profile.category ?? "general"),
        tags: Array.isArray(profile.tags) ? profile.tags : [],
        capabilities: Array.isArray(profile.capabilities) ? profile.capabilities : [],
        limitations: Array.isArray(profile.limitations) ? profile.limitations : [],
        exampleTasks: Array.isArray(profile.exampleTasks) ? profile.exampleTasks : [],
        status: profile.status ?? "active",
        connectionStatus: profile.connectionStatus ?? "manual",
        endpointKind: profile.endpointKind ?? "manual",
        endpointUrl: profile.endpointUrl ?? null,
        a2aCardJson: profile.a2aCardJson ?? null,
        source: profile.source ?? "starter",
        createdAt: now,
        updatedAt: now,
    }));
}
function createVolatilePreview(params) {
    const profiles = starterProfilesAsRuntimeProfiles();
    const result = createLocalMatch({
        requestText: params.requestText,
        profiles,
        maxCandidates: 4,
        fallbackReason: params.fallbackReason,
    });
    const preview = previewPayload(result);
    const full = fullPayload(result, []);
    return {
        id: `volatile-${randomBytes(8).toString("hex")}`,
        claimToken: params.claimToken,
        expiresAt: params.expiresAt,
        requestText: params.requestText,
        source: params.source,
        preview,
        full,
        providerStatus: result.providerStatus,
        localFallback: true,
        volatile: true,
    };
}
function fullPayload(result, candidateRows) {
    return {
        summary: result.summary,
        followupQuestion: result.followupQuestion,
        providerStatus: result.providerStatus,
        localFallback: result.localFallback,
        provider: result.provider,
        model: result.model,
        fallbackReason: result.fallbackReason,
        providerDiagnostics: result.providerDiagnostics ?? [],
        candidates: result.candidates.map((candidate, index) => ({
            id: candidateRows[index]?.id,
            agentProfileId: candidate.profile.id,
            slug: candidate.profile.slug,
            name: candidate.profile.name,
            rank: candidate.rank,
            score: candidate.score,
            confidence: candidate.confidence,
            reasons: candidate.reasons,
            bestFor: candidate.bestFor,
            limits: candidate.limits,
            nextAction: candidate.nextAction,
            profile: toPublicAgentProfile(candidate.profile),
        })),
    };
}
async function persistCandidates(runId, result) {
    if (result.candidates.length === 0)
        return [];
    return db
        .insert(agentMatchCandidates)
        .values(result.candidates.map((candidate) => ({
        matchRunId: runId,
        agentProfileId: candidate.profile.id,
        rank: candidate.rank,
        score: candidate.score,
        confidence: candidate.confidence,
        reasons: candidate.reasons,
        limits: candidate.limits,
        nextAction: candidate.nextAction,
        profileSnapshot: candidateProfileSnapshot(candidate),
    })))
        .returning();
}
async function createRunAndMatch(params) {
    const [run] = await db
        .insert(agentMatchRuns)
        .values({
        userId: params.userId,
        anonymousClaimTokenHash: params.claimTokenHash,
        requestText: params.requestText,
        source: params.source,
        status: params.preview ? "preview" : "completed",
        expiresAt: params.expiresAt,
    })
        .returning();
    const profiles = await listActiveAgentProfiles();
    const result = await matchAgents({
        runId: run.id,
        requestText: params.requestText,
        locale: params.locale,
        maxCandidates: 4,
        profiles,
    });
    const candidateRows = await persistCandidates(run.id, result);
    const preview = previewPayload(result);
    const full = fullPayload(result, candidateRows);
    const [updated] = await db
        .update(agentMatchRuns)
        .set({
        status: params.preview ? "preview" : "completed",
        providerStatus: result.providerStatus,
        localFallback: result.localFallback,
        provider: result.provider,
        model: result.model,
        previewPayloadJson: preview,
        fullPayloadJson: full,
        updatedAt: new Date(),
    })
        .where(eq(agentMatchRuns.id, run.id))
        .returning();
    return { run: updated, preview, full };
}
async function serializeRun(run) {
    const candidates = await db
        .select()
        .from(agentMatchCandidates)
        .where(eq(agentMatchCandidates.matchRunId, run.id))
        .orderBy(agentMatchCandidates.rank);
    return {
        id: run.id,
        requestText: run.requestText,
        source: run.source,
        status: run.status,
        providerStatus: run.providerStatus,
        localFallback: run.localFallback,
        provider: run.provider,
        model: run.model,
        preview: run.previewPayloadJson,
        full: run.fullPayloadJson,
        candidates,
        claimedAt: run.claimedAt,
        expiresAt: run.expiresAt,
        createdAt: run.createdAt,
        updatedAt: run.updatedAt,
    };
}
export async function agentMatchRoutes(app) {
    app.post("/preview", async (request, reply) => {
        if (!checkPreviewRate(request)) {
            return sendError(reply, 429, "RATE_LIMITED", "Too many preview requests. Try again shortly.");
        }
        const normalized = normalizeMatchRequest(readBody(request));
        if (!normalized.ok)
            return sendError(reply, 400, "VALIDATION_ERROR", normalized.error);
        const claim = createClaimToken();
        const expiresAt = new Date(Date.now() + CLAIM_TTL_MS);
        try {
            const { run, preview } = await createRunAndMatch({
                requestText: normalized.requestText,
                source: normalized.source,
                locale: normalized.locale,
                claimTokenHash: claim.hash,
                expiresAt,
                preview: true,
            });
            return {
                ok: true,
                data: {
                    id: run.id,
                    claimToken: claim.token,
                    expiresAt,
                    preview,
                    providerStatus: run.providerStatus,
                    localFallback: run.localFallback,
                },
            };
        }
        catch (error) {
            request.log.error({ code: "preview_persistence_unavailable", errorName: error instanceof Error ? error.name : typeof error }, "Agent match preview persistence failed; returning volatile local fallback");
            return {
                ok: true,
                data: createVolatilePreview({
                    requestText: normalized.requestText,
                    source: normalized.source,
                    locale: normalized.locale,
                    claimToken: claim.token,
                    expiresAt,
                    fallbackReason: "preview_persistence_unavailable",
                }),
            };
        }
    });
    app.post("/", { preHandler: [requireAuth] }, async (request, reply) => {
        const normalized = normalizeMatchRequest(readBody(request));
        if (!normalized.ok)
            return sendError(reply, 400, "VALIDATION_ERROR", normalized.error);
        const { run } = await createRunAndMatch({
            userId: request.user.id,
            requestText: normalized.requestText,
            source: normalized.source,
            locale: normalized.locale,
            preview: false,
        });
        return { ok: true, data: await serializeRun(run) };
    });
    app.get("/", { preHandler: [requireAuth] }, async (request) => {
        const rows = await db
            .select()
            .from(agentMatchRuns)
            .where(eq(agentMatchRuns.userId, request.user.id))
            .orderBy(desc(agentMatchRuns.createdAt))
            .limit(50);
        return { ok: true, data: rows.map((run) => ({ ...run, anonymousClaimTokenHash: undefined })) };
    });
    app.post("/claim", { preHandler: [requireAuth] }, async (request, reply) => {
        const token = readString(readBody(request).claimToken);
        if (!token)
            return sendError(reply, 400, "VALIDATION_ERROR", "claimToken is required");
        const [run] = await db
            .select()
            .from(agentMatchRuns)
            .where(eq(agentMatchRuns.anonymousClaimTokenHash, claimTokenHash(token)))
            .limit(1);
        if (!run)
            return sendError(reply, 404, "NOT_FOUND", "Match preview was not found");
        if (run.expiresAt && run.expiresAt < new Date()) {
            await db.update(agentMatchRuns).set({ status: "expired", updatedAt: new Date() }).where(eq(agentMatchRuns.id, run.id));
            return reply.status(410).send({
                ok: false,
                error: { code: "CLAIM_EXPIRED", message: "Match preview expired" },
                data: { requestText: run.requestText, source: run.source, canRerun: true },
            });
        }
        if (run.userId && run.userId !== request.user.id) {
            return sendError(reply, 403, "FORBIDDEN", "Match preview belongs to another user");
        }
        const [claimed] = await db
            .update(agentMatchRuns)
            .set({
            userId: request.user.id,
            status: "claimed",
            claimedAt: new Date(),
            anonymousClaimTokenHash: null,
            updatedAt: new Date(),
        })
            .where(eq(agentMatchRuns.id, run.id))
            .returning();
        return { ok: true, data: await serializeRun(claimed) };
    });
    app.get("/:id", { preHandler: [requireAuth] }, async (request, reply) => {
        const { id } = request.params;
        const [run] = await db
            .select()
            .from(agentMatchRuns)
            .where(and(eq(agentMatchRuns.id, id), eq(agentMatchRuns.userId, request.user.id)))
            .limit(1);
        if (!run)
            return sendError(reply, 404, "NOT_FOUND", "Match run not found");
        return { ok: true, data: await serializeRun(run) };
    });
}
//# sourceMappingURL=agent-matches.js.map