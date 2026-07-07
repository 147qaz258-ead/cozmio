import { asc, eq, sql } from "drizzle-orm";
import { db } from "../db/index.js";
import { agentProfiles } from "../db/schema.js";
export const starterAgentProfiles = [
    {
        slug: "cozmio-desktop-agent",
        name: "Cozmio Desktop Agent",
        summary: "General desktop-side task continuation for code, documents, and automation planning.",
        category: "automation",
        tags: ["desktop", "automation", "code", "documents"],
        capabilities: ["Continue a task from a desktop context", "Plan implementation steps", "Prepare follow-up work"],
        limitations: ["Starter profile only", "No external A2A execution is enabled from this web API"],
        exampleTasks: ["Continue a product implementation task", "Prepare a code change checklist"],
        status: "active",
        connectionStatus: "manual",
        endpointKind: "manual",
        source: "starter",
        a2aCardJson: {
            schema: "starter-agent-card-v1",
            name: "Cozmio Desktop Agent",
            skills: ["task-continuation", "implementation-planning"],
        },
    },
    {
        slug: "claude-code-executor",
        name: "Claude Code Executor",
        summary: "Code implementation and debugging profile for repository-scoped engineering tasks.",
        category: "code",
        tags: ["code", "debugging", "refactor", "tests"],
        capabilities: ["Inspect code", "Make scoped patches", "Run build and test commands"],
        limitations: ["Requires authenticated task creation", "Web match does not execute repository changes"],
        exampleTasks: ["Fix a failing API route", "Refactor a component without changing behavior"],
        status: "active",
        connectionStatus: "manual",
        endpointKind: "manual",
        source: "starter",
        a2aCardJson: {
            schema: "starter-agent-card-v1",
            name: "Claude Code Executor",
            skills: ["code-editing", "debugging", "verification"],
        },
    },
    {
        slug: "research-scout",
        name: "Research Scout",
        summary: "Research and source review profile for web, paper, and product comparison work.",
        category: "research",
        tags: ["research", "sources", "analysis", "report"],
        capabilities: ["Compare sources", "Summarize evidence", "Prepare structured research notes"],
        limitations: ["Starter profile only", "External browsing or data access must be authorized by the caller"],
        exampleTasks: ["Compare provider options", "Summarize a technical reference"],
        status: "active",
        connectionStatus: "manual",
        endpointKind: "manual",
        source: "starter",
        a2aCardJson: {
            schema: "starter-agent-card-v1",
            name: "Research Scout",
            skills: ["source-review", "comparison", "research-notes"],
        },
    },
    {
        slug: "design-relay",
        name: "Design Relay",
        summary: "UI and product design profile for pages, interaction states, and visual systems.",
        category: "design",
        tags: ["design", "ui", "ux", "motion", "prototype"],
        capabilities: ["Shape page flows", "Review visual hierarchy", "Translate product goals into UI states"],
        limitations: ["Starter profile only", "Does not replace visual QA or browser screenshots"],
        exampleTasks: ["Redesign a landing page", "Plan a match-result interaction"],
        status: "active",
        connectionStatus: "manual",
        endpointKind: "manual",
        source: "starter",
        a2aCardJson: {
            schema: "starter-agent-card-v1",
            name: "Design Relay",
            skills: ["ui-design", "interaction-design", "motion-planning"],
        },
    },
    {
        slug: "automation-runner",
        name: "Automation Runner",
        summary: "Workflow automation profile for repeatable operations and service handoffs.",
        category: "automation",
        tags: ["automation", "workflow", "integration", "scripts"],
        capabilities: ["Map repeatable steps", "Prepare integration plans", "Create execution checklists"],
        limitations: ["Starter profile only", "No production automation is run by the match endpoint"],
        exampleTasks: ["Plan a recurring status check", "Draft a service integration workflow"],
        status: "active",
        connectionStatus: "manual",
        endpointKind: "manual",
        source: "starter",
        a2aCardJson: {
            schema: "starter-agent-card-v1",
            name: "Automation Runner",
            skills: ["workflow-design", "integration-planning"],
        },
    },
    {
        slug: "data-analyst-pro",
        name: "Data Analyst Pro",
        summary: "Data analysis profile for cleanup, charts, and structured reporting.",
        category: "research",
        tags: ["data", "analysis", "charts", "report"],
        capabilities: ["Prepare data analysis plans", "Suggest chart structures", "Summarize table findings"],
        limitations: ["Starter profile only", "No user files are sent to match providers"],
        exampleTasks: ["Analyze a CSV after upload", "Plan a dashboard summary"],
        status: "active",
        connectionStatus: "manual",
        endpointKind: "manual",
        source: "starter",
        a2aCardJson: {
            schema: "starter-agent-card-v1",
            name: "Data Analyst Pro",
            skills: ["data-analysis", "visualization-planning"],
        },
    },
    {
        slug: "doc-writer",
        name: "Doc Writer",
        summary: "Writing profile for product, technical, and launch documentation.",
        category: "writing",
        tags: ["writing", "docs", "content", "technical"],
        capabilities: ["Draft docs", "Structure technical explanations", "Prepare release copy"],
        limitations: ["Starter profile only", "Generated writing still needs review before publishing"],
        exampleTasks: ["Draft a product update", "Turn implementation notes into documentation"],
        status: "active",
        connectionStatus: "manual",
        endpointKind: "manual",
        source: "starter",
        a2aCardJson: {
            schema: "starter-agent-card-v1",
            name: "Doc Writer",
            skills: ["technical-writing", "product-copy"],
        },
    },
];
export async function ensureAgentProfiles() {
    const [countResult] = await db.select({ count: sql `count(*)` }).from(agentProfiles);
    const count = Number(countResult?.count ?? 0);
    if (count === 0) {
        await db.insert(agentProfiles).values(starterAgentProfiles).onConflictDoNothing();
    }
    return db.select().from(agentProfiles).orderBy(asc(agentProfiles.name));
}
export async function listActiveAgentProfiles() {
    await ensureAgentProfiles();
    return db.select().from(agentProfiles).where(eq(agentProfiles.status, "active")).orderBy(asc(agentProfiles.name));
}
export function toProfileSummary(profile) {
    return {
        id: profile.id,
        slug: profile.slug,
        name: profile.name,
        summary: profile.summary,
        category: profile.category,
        tags: profile.tags,
        capabilities: profile.capabilities,
        limitations: profile.limitations,
        exampleTasks: profile.exampleTasks,
        status: profile.status,
        source: profile.source,
    };
}
export function toPublicAgentProfile(profile) {
    return {
        ...toProfileSummary(profile),
        connectionStatus: profile.connectionStatus,
        endpointKind: profile.endpointKind,
        a2aCardJson: profile.a2aCardJson,
        createdAt: profile.createdAt,
        updatedAt: profile.updatedAt,
    };
}
export function toAdminAgentProfile(profile) {
    return {
        ...toPublicAgentProfile(profile),
        endpointUrl: profile.endpointUrl,
        description: profile.summary,
        categories: [profile.category],
        connected: profile.status === "active",
    };
}
//# sourceMappingURL=agent-profiles.js.map