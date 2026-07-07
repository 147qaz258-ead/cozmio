import { pgTable, uuid, text, timestamp, boolean, jsonb, pgEnum, integer } from "drizzle-orm/pg-core";
import { sql } from "drizzle-orm";
// Enums
export const userRoleEnum = pgEnum("user_role", ["user", "admin"]);
export const tokenTypeEnum = pgEnum("token_type", ["otp", "magic_link", "session"]);
export const applicationStatusEnum = pgEnum("application_status", ["new", "reviewed", "invited", "rejected"]);
export const taskStatusEnum = pgEnum("task_status", ["submitted", "queued", "processing", "needs_review", "done", "failed", "cancelled"]);
export const taskEventTypeEnum = pgEnum("task_event_type", ["created", "status_change", "note_added", "email_sent", "result_added"]);
export const platformEnum = pgEnum("platform", ["windows", "macos", "linux"]);
export const accessLevelEnum = pgEnum("access_level", ["public", "beta", "desktop", "hardware"]);
export const publishStatusEnum = pgEnum("publish_status", ["draft", "published"]);
export const agentProfileStatusEnum = pgEnum("agent_profile_status", ["draft", "active", "hidden", "disabled"]);
export const agentConnectionStatusEnum = pgEnum("agent_connection_status", ["online", "offline", "manual", "unknown"]);
export const agentEndpointKindEnum = pgEnum("agent_endpoint_kind", ["internal", "manual", "openrouter", "a2a", "external_url"]);
export const agentMatchRunStatusEnum = pgEnum("agent_match_run_status", ["preview", "completed", "claimed", "failed", "expired"]);
export const agentMatchProviderStatusEnum = pgEnum("agent_match_provider_status", [
    "not_run",
    "provider_success",
    "provider_error",
    "local_fallback",
]);
export const aiProviderRunStatusEnum = pgEnum("ai_provider_run_status", ["success", "error", "fallback"]);
// Tables
export const users = pgTable("users", {
    id: uuid("id").defaultRandom().primaryKey(),
    email: text("email").unique().notNull(),
    name: text("name"),
    role: userRoleEnum("role").default("user").notNull(),
    webAccess: boolean("web_access").default(true).notNull(),
    betaAccess: boolean("beta_access").default(false).notNull(),
    desktopAccess: boolean("desktop_access").default(false).notNull(),
    hardwareAccess: boolean("hardware_access").default(false).notNull(),
    inviteCode: text("invite_code").unique(),
    createdAt: timestamp("created_at").defaultNow().notNull(),
    updatedAt: timestamp("updated_at").defaultNow().notNull(),
});
export const sessions = pgTable("sessions", {
    id: uuid("id").defaultRandom().primaryKey(),
    userId: uuid("user_id").references(() => users.id, { onDelete: "cascade" }),
    email: text("email").notNull(),
    token: text("token").unique().notNull(),
    tokenType: tokenTypeEnum("token_type").notNull(),
    expiresAt: timestamp("expires_at").notNull(),
    createdAt: timestamp("created_at").defaultNow().notNull(),
});
export const applications = pgTable("applications", {
    id: uuid("id").defaultRandom().primaryKey(),
    name: text("name").notNull(),
    email: text("email").notNull(),
    company: text("company"),
    role: text("role"),
    useCase: text("use_case"),
    source: text("source"),
    status: applicationStatusEnum("status").default("new").notNull(),
    adminNote: text("admin_note"),
    createdAt: timestamp("created_at").defaultNow().notNull(),
    updatedAt: timestamp("updated_at").defaultNow().notNull(),
});
export const waitlist = pgTable("waitlist", {
    id: uuid("id").defaultRandom().primaryKey(),
    email: text("email").unique().notNull(),
    name: text("name"),
    createdAt: timestamp("created_at").defaultNow().notNull(),
});
export const tasks = pgTable("tasks", {
    id: uuid("id").defaultRandom().primaryKey(),
    userId: uuid("user_id").references(() => users.id, { onDelete: "set null" }),
    email: text("email").notNull(),
    title: text("title").notNull(),
    prompt: text("prompt").notNull(),
    sourceUrl: text("source_url"),
    sourceType: text("source_type").default("manual"),
    status: taskStatusEnum("status").default("submitted").notNull(),
    resultSummary: text("result_summary"),
    resultPayload: jsonb("result_payload"),
    errorMessage: text("error_message"),
    internalNote: text("internal_note"),
    shareToken: text("share_token").unique(),
    createdAt: timestamp("created_at").defaultNow().notNull(),
    updatedAt: timestamp("updated_at").defaultNow().notNull(),
});
export const taskEvents = pgTable("task_events", {
    id: uuid("id").defaultRandom().primaryKey(),
    taskId: uuid("task_id").references(() => tasks.id, { onDelete: "cascade" }).notNull(),
    eventType: taskEventTypeEnum("event_type").notNull(),
    message: text("message"),
    metadata: jsonb("metadata"),
    createdAt: timestamp("created_at").defaultNow().notNull(),
});
export const downloadVersions = pgTable("download_versions", {
    id: uuid("id").defaultRandom().primaryKey(),
    version: text("version").notNull(),
    platform: platformEnum("platform").notNull(),
    fileKey: text("file_key").notNull(),
    changelog: text("changelog"),
    accessLevel: accessLevelEnum("access_level").default("public").notNull(),
    isLatest: boolean("is_latest").default(false).notNull(),
    isActive: boolean("is_active").default(true).notNull(),
    createdAt: timestamp("created_at").defaultNow().notNull(),
    updatedAt: timestamp("updated_at").defaultNow().notNull(),
});
export const adminSessions = pgTable("admin_sessions", {
    id: uuid("id").defaultRandom().primaryKey(),
    email: text("email").notNull(),
    token: text("token").unique().notNull(),
    expiresAt: timestamp("expires_at").notNull(),
    createdAt: timestamp("created_at").defaultNow().notNull(),
});
export const volumes = pgTable("volumes", {
    id: uuid("id").defaultRandom().primaryKey(),
    volNumber: text("vol_number").notNull(),
    title: text("title").notNull(),
    description: text("description"),
    coverImage: text("cover_image"),
    status: publishStatusEnum("status").default("draft").notNull(),
    createdAt: timestamp("created_at").defaultNow().notNull(),
    updatedAt: timestamp("updated_at").defaultNow().notNull(),
});
export const articles = pgTable("articles", {
    id: uuid("id").defaultRandom().primaryKey(),
    volId: uuid("vol_id").references(() => volumes.id, { onDelete: "cascade" }).notNull(),
    order: text("order").default("0").notNull(),
    title: text("title").notNull(),
    slug: text("slug").unique().notNull(),
    content: text("content").notNull(),
    videoUrl: text("video_url"),
    createdAt: timestamp("created_at").defaultNow().notNull(),
    updatedAt: timestamp("updated_at").defaultNow().notNull(),
});
export const posts = pgTable("posts", {
    id: uuid("id").defaultRandom().primaryKey(),
    slug: text("slug").unique().notNull(),
    title: text("title").notNull(),
    summary: text("summary"),
    content: text("content").notNull(),
    coverImage: text("cover_image"),
    category: text("category").default("general").notNull(),
    tags: jsonb("tags").default(sql `'[]'::jsonb`),
    status: publishStatusEnum("status").default("draft").notNull(),
    publishedAt: timestamp("published_at"),
    createdAt: timestamp("created_at").defaultNow().notNull(),
    updatedAt: timestamp("updated_at").defaultNow().notNull(),
});
export const agentProfiles = pgTable("agent_profiles", {
    id: uuid("id").defaultRandom().primaryKey(),
    slug: text("slug").unique().notNull(),
    name: text("name").notNull(),
    summary: text("summary").notNull(),
    category: text("category").default("general").notNull(),
    tags: jsonb("tags").$type().default(sql `'[]'::jsonb`).notNull(),
    capabilities: jsonb("capabilities").$type().default(sql `'[]'::jsonb`).notNull(),
    limitations: jsonb("limitations").$type().default(sql `'[]'::jsonb`).notNull(),
    exampleTasks: jsonb("example_tasks").$type().default(sql `'[]'::jsonb`).notNull(),
    status: agentProfileStatusEnum("status").default("active").notNull(),
    connectionStatus: agentConnectionStatusEnum("connection_status").default("unknown").notNull(),
    endpointKind: agentEndpointKindEnum("endpoint_kind").default("manual").notNull(),
    endpointUrl: text("endpoint_url"),
    a2aCardJson: jsonb("a2a_card_json").$type(),
    source: text("source").default("starter").notNull(),
    createdAt: timestamp("created_at").defaultNow().notNull(),
    updatedAt: timestamp("updated_at").defaultNow().notNull(),
});
export const agentMatchRuns = pgTable("agent_match_runs", {
    id: uuid("id").defaultRandom().primaryKey(),
    userId: uuid("user_id").references(() => users.id, { onDelete: "set null" }),
    anonymousClaimTokenHash: text("anonymous_claim_token_hash").unique(),
    requestText: text("request_text").notNull(),
    source: text("source").default("unknown").notNull(),
    status: agentMatchRunStatusEnum("status").default("preview").notNull(),
    providerStatus: agentMatchProviderStatusEnum("provider_status").default("not_run").notNull(),
    localFallback: boolean("local_fallback").default(false).notNull(),
    provider: text("provider"),
    model: text("model"),
    previewPayloadJson: jsonb("preview_payload_json").$type(),
    fullPayloadJson: jsonb("full_payload_json").$type(),
    claimedAt: timestamp("claimed_at"),
    expiresAt: timestamp("expires_at"),
    createdAt: timestamp("created_at").defaultNow().notNull(),
    updatedAt: timestamp("updated_at").defaultNow().notNull(),
});
export const agentMatchCandidates = pgTable("agent_match_candidates", {
    id: uuid("id").defaultRandom().primaryKey(),
    matchRunId: uuid("match_run_id").references(() => agentMatchRuns.id, { onDelete: "cascade" }).notNull(),
    agentProfileId: uuid("agent_profile_id").references(() => agentProfiles.id, { onDelete: "set null" }),
    rank: integer("rank").notNull(),
    score: integer("score").notNull(),
    confidence: text("confidence").default("medium").notNull(),
    reasons: jsonb("reasons").$type().default(sql `'[]'::jsonb`).notNull(),
    limits: jsonb("limits").$type().default(sql `'[]'::jsonb`).notNull(),
    nextAction: text("next_action").default("create_task").notNull(),
    profileSnapshot: jsonb("profile_snapshot").$type().notNull(),
    createdAt: timestamp("created_at").defaultNow().notNull(),
});
export const aiProviderRuns = pgTable("ai_provider_runs", {
    id: uuid("id").defaultRandom().primaryKey(),
    matchRunId: uuid("match_run_id").references(() => agentMatchRuns.id, { onDelete: "cascade" }),
    provider: text("provider").notNull(),
    model: text("model").notNull(),
    status: aiProviderRunStatusEnum("status").notNull(),
    latencyMs: integer("latency_ms"),
    inputHash: text("input_hash").notNull(),
    rawOutput: text("raw_output"),
    parsedOutputJson: jsonb("parsed_output_json").$type(),
    errorMessage: text("error_message"),
    auditMetadata: jsonb("audit_metadata").$type(),
    createdAt: timestamp("created_at").defaultNow().notNull(),
});
//# sourceMappingURL=schema.js.map