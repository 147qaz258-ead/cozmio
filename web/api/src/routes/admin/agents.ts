import { FastifyInstance, FastifyReply } from "fastify";
import { asc, eq, inArray } from "drizzle-orm";
import { db } from "../../db/index.js";
import { agentProfiles } from "../../db/schema.js";
import { requireAdmin } from "../../middleware/require-admin.js";
import { ensureAgentProfiles, toAdminAgentProfile, type AgentProfile, type AgentProfileInsert } from "../../services/agent-profiles.js";

const profileStatuses = new Set(["draft", "active", "hidden", "disabled"]);
const connectionStatuses = new Set(["online", "offline", "manual", "unknown"]);
const endpointKinds = new Set(["internal", "manual", "openrouter", "a2a", "external_url"]);

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

function readString(value: unknown): string | undefined {
  return typeof value === "string" && value.trim().length > 0 ? value.trim() : undefined;
}

function readStringArray(value: unknown): string[] | undefined {
  if (!Array.isArray(value)) return undefined;
  return value.filter((item): item is string => typeof item === "string").map((item) => item.trim()).filter(Boolean);
}

function validationError(reply: FastifyReply, message: string) {
  return reply.status(400).send({ ok: false, error: { code: "VALIDATION_ERROR", message } });
}

type AgentProfileImportInvalid = {
  index: number;
  slug?: string;
  errors: string[];
};

type AgentProfileImportValid = {
  index: number;
  values: AgentProfileInsert;
};

function readProfilesImportItems(body: unknown): unknown[] | null {
  if (Array.isArray(body)) return body;
  if (!isRecord(body)) return null;
  if (Array.isArray(body.agents)) return body.agents;
  if (Array.isArray(body.profiles)) return body.profiles;
  return null;
}

function readStringArrayForImport(body: Record<string, unknown>, field: string, errors: string[]): string[] {
  const value = body[field];
  if (value === undefined) return [];
  if (!Array.isArray(value)) {
    errors.push(`${field} must be an array of strings`);
    return [];
  }

  const strings: string[] = [];
  value.forEach((item, index) => {
    if (typeof item !== "string") {
      errors.push(`${field}[${index}] must be a string`);
      return;
    }
    const trimmed = item.trim();
    if (trimmed.length > 0 && !strings.includes(trimmed)) strings.push(trimmed);
  });
  return strings;
}

function normalizeImportEnum<T extends AgentProfileInsert["status" | "connectionStatus" | "endpointKind"]>(
  value: unknown,
  allowed: Set<string>,
  field: string,
  fallback: T,
  errors: string[]
): T {
  if (value !== undefined && value !== null && typeof value !== "string") {
    errors.push(`${field} must be a string`);
    return fallback;
  }
  const text = readString(value);
  if (!text) return fallback;
  if (!allowed.has(text)) {
    errors.push(`${field} must be one of: ${Array.from(allowed).join(", ")}`);
    return fallback;
  }
  return text as T;
}

function normalizeImportProfile(item: unknown, index: number): AgentProfileImportValid | { invalid: AgentProfileImportInvalid } {
  if (!isRecord(item)) {
    return { invalid: { index, errors: ["profile must be an object"] } };
  }

  const errors: string[] = [];
  const slug = readString(item.slug);
  const name = readString(item.name);
  const summary = readString(item.summary) ?? readString(item.description);
  const category = readString(item.category) ?? readStringArray(item.categories)?.[0] ?? "general";
  const endpointUrl = item.endpointUrl === null ? null : readString(item.endpointUrl) ?? null;
  let a2aCardJson: Record<string, unknown> | null = null;

  if (!slug) errors.push("slug is required");
  if (!name) errors.push("name is required");
  if (!summary) errors.push("summary is required");
  if (item.category !== undefined && item.category !== null && typeof item.category !== "string") {
    errors.push("category must be a string");
  }
  if (item.source !== undefined && item.source !== null && typeof item.source !== "string") {
    errors.push("source must be a string");
  }
  if (item.endpointUrl !== undefined && item.endpointUrl !== null && typeof item.endpointUrl !== "string") {
    errors.push("endpointUrl must be a string or null");
  }
  if (item.a2aCardJson !== undefined && item.a2aCardJson !== null) {
    if (isRecord(item.a2aCardJson)) {
      a2aCardJson = item.a2aCardJson;
    } else {
      errors.push("a2aCardJson must be a JSON object or null");
    }
  }

  const status = normalizeImportEnum(item.status, profileStatuses, "status", "draft", errors);
  const connectionStatus = normalizeImportEnum(item.connectionStatus, connectionStatuses, "connectionStatus", "unknown", errors);
  const endpointKind = normalizeImportEnum(item.endpointKind, endpointKinds, "endpointKind", "manual", errors);

  const tags = readStringArrayForImport(item, "tags", errors);
  const capabilities = readStringArrayForImport(item, "capabilities", errors);
  const limitations = readStringArrayForImport(item, "limitations", errors);
  const exampleTasks = readStringArrayForImport(item, "exampleTasks", errors);

  if (errors.length > 0 || !slug || !name || !summary) {
    return { invalid: { index, slug, errors } };
  }

  return {
    index,
    values: {
      slug,
      name,
      summary,
      category,
      tags,
      capabilities,
      limitations,
      exampleTasks,
      status,
      connectionStatus,
      endpointKind,
      endpointUrl,
      a2aCardJson,
      source: readString(item.source) ?? "admin-import",
    },
  };
}

async function importAgentProfiles(items: unknown[]) {
  const invalidItems: AgentProfileImportInvalid[] = [];
  const validBySlug = new Map<string, AgentProfileImportValid>();
  let duplicateCount = 0;

  items.forEach((item, index) => {
    const normalized = normalizeImportProfile(item, index);
    if ("invalid" in normalized) {
      invalidItems.push(normalized.invalid);
      return;
    }
    if (validBySlug.has(normalized.values.slug)) duplicateCount += 1;
    validBySlug.set(normalized.values.slug, normalized);
  });

  const validItems = Array.from(validBySlug.values());
  const slugs = validItems.map((item) => item.values.slug);
  const existingRows =
    slugs.length > 0
      ? await db.select({ slug: agentProfiles.slug }).from(agentProfiles).where(inArray(agentProfiles.slug, slugs))
      : [];
  const existingSlugs = new Set(existingRows.map((row) => row.slug));
  const importedProfiles: AgentProfile[] = [];
  let created = 0;
  let updated = 0;

  for (const item of validItems) {
    const existed = existingSlugs.has(item.values.slug);
    const [profile] = await db
      .insert(agentProfiles)
      .values(item.values)
      .onConflictDoUpdate({
        target: agentProfiles.slug,
        set: { ...item.values, updatedAt: new Date() },
      })
      .returning();

    if (profile) importedProfiles.push(profile);
    if (existed) {
      updated += 1;
    } else {
      created += 1;
    }
  }

  return {
    created,
    updated,
    invalid: invalidItems.length,
    deduplicated: duplicateCount,
    imported: importedProfiles.length,
    invalidItems,
    profiles: importedProfiles,
  };
}

function buildCreateValues(body: Record<string, unknown>): AgentProfileInsert | null {
  const slug = readString(body.slug);
  const name = readString(body.name);
  const summary = readString(body.summary) ?? readString(body.description);
  if (!slug || !name || !summary) return null;

  const category = readString(body.category) ?? readStringArray(body.categories)?.[0] ?? "general";
  const status = readString(body.status);
  const connectionStatus = readString(body.connectionStatus);
  const endpointKind = readString(body.endpointKind);

  return {
    slug,
    name,
    summary,
    category,
    tags: readStringArray(body.tags) ?? [],
    capabilities: readStringArray(body.capabilities) ?? [],
    limitations: readStringArray(body.limitations) ?? [],
    exampleTasks: readStringArray(body.exampleTasks) ?? [],
    status: profileStatuses.has(status ?? "") ? (status as AgentProfileInsert["status"]) : "draft",
    connectionStatus: connectionStatuses.has(connectionStatus ?? "")
      ? (connectionStatus as AgentProfileInsert["connectionStatus"])
      : "unknown",
    endpointKind: endpointKinds.has(endpointKind ?? "") ? (endpointKind as AgentProfileInsert["endpointKind"]) : "manual",
    endpointUrl: readString(body.endpointUrl),
    a2aCardJson: isRecord(body.a2aCardJson) ? body.a2aCardJson : undefined,
    source: readString(body.source) ?? "admin",
  };
}

function buildPatchValues(body: Record<string, unknown>): Partial<AgentProfileInsert> {
  const patch: Partial<AgentProfileInsert> = {};
  const name = readString(body.name);
  const summary = readString(body.summary) ?? readString(body.description);
  const slug = readString(body.slug);
  const category = readString(body.category) ?? readStringArray(body.categories)?.[0];
  const status = readString(body.status);
  const connectionStatus = readString(body.connectionStatus);
  const endpointKind = readString(body.endpointKind);
  const source = readString(body.source);
  const tags = readStringArray(body.tags);
  const capabilities = readStringArray(body.capabilities);
  const limitations = readStringArray(body.limitations);
  const exampleTasks = readStringArray(body.exampleTasks);

  if (slug) patch.slug = slug;
  if (name) patch.name = name;
  if (summary) patch.summary = summary;
  if (category) patch.category = category;
  if (tags) patch.tags = tags;
  if (capabilities) patch.capabilities = capabilities;
  if (limitations) patch.limitations = limitations;
  if (exampleTasks) patch.exampleTasks = exampleTasks;
  if (profileStatuses.has(status ?? "")) patch.status = status as AgentProfileInsert["status"];
  if (typeof body.connected === "boolean") patch.status = body.connected ? "active" : "disabled";
  if (connectionStatuses.has(connectionStatus ?? "")) {
    patch.connectionStatus = connectionStatus as AgentProfileInsert["connectionStatus"];
  }
  if (endpointKinds.has(endpointKind ?? "")) patch.endpointKind = endpointKind as AgentProfileInsert["endpointKind"];
  if (typeof body.endpointUrl === "string" || body.endpointUrl === null) patch.endpointUrl = readString(body.endpointUrl) ?? null;
  if (isRecord(body.a2aCardJson) || body.a2aCardJson === null) {
    patch.a2aCardJson = isRecord(body.a2aCardJson) ? body.a2aCardJson : null;
  }
  if (source) patch.source = source;

  return patch;
}

export async function adminAgentsRoutes(app: FastifyInstance) {
  app.get("/agents", { preHandler: [requireAdmin] }, async () => {
    await ensureAgentProfiles();
    const rows = await db.select().from(agentProfiles).orderBy(asc(agentProfiles.name));
    return { ok: true, data: rows.map(toAdminAgentProfile) };
  });

  app.post("/agents", { preHandler: [requireAdmin] }, async (request, reply) => {
    const body = isRecord(request.body) ? request.body : {};
    const values = buildCreateValues(body);
    if (!values) return validationError(reply, "slug, name, and summary are required");

    const [created] = await db
      .insert(agentProfiles)
      .values(values)
      .onConflictDoUpdate({
        target: agentProfiles.slug,
        set: { ...values, updatedAt: new Date() },
      })
      .returning();

    return { ok: true, data: toAdminAgentProfile(created) };
  });

  app.post("/agents/import", { preHandler: [requireAdmin] }, async (request, reply) => {
    const items = readProfilesImportItems(request.body);
    if (!items) return validationError(reply, "Expected a JSON array or an object with agents/profiles array");

    const result = await importAgentProfiles(items);
    return {
      ok: true,
      data: {
        created: result.created,
        updated: result.updated,
        invalid: result.invalid,
        deduplicated: result.deduplicated,
        imported: result.imported,
        invalidItems: result.invalidItems,
        profiles: result.profiles.map(toAdminAgentProfile),
      },
    };
  });

  app.patch("/agents/:id", { preHandler: [requireAdmin] }, async (request, reply) => {
    const { id } = request.params as { id: string };
    const body = isRecord(request.body) ? request.body : {};
    const patch = buildPatchValues(body);
    if (Object.keys(patch).length === 0) return validationError(reply, "No supported profile fields supplied");

    const [updated] = await db
      .update(agentProfiles)
      .set({ ...patch, updatedAt: new Date() })
      .where(eq(agentProfiles.id, id))
      .returning();

    if (!updated) return reply.status(404).send({ ok: false, error: { code: "NOT_FOUND", message: "Agent profile not found" } });
    return { ok: true, data: toAdminAgentProfile(updated) };
  });

  app.delete("/agents/:id", { preHandler: [requireAdmin] }, async (request, reply) => {
    const { id } = request.params as { id: string };
    const [updated] = await db
      .update(agentProfiles)
      .set({ status: "disabled", updatedAt: new Date() })
      .where(eq(agentProfiles.id, id))
      .returning();

    if (!updated) return reply.status(404).send({ ok: false, error: { code: "NOT_FOUND", message: "Agent profile not found" } });
    return { ok: true, data: toAdminAgentProfile(updated) };
  });
}
