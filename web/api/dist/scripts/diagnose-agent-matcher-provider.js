import { createHash } from "node:crypto";
import { callOpenRouter } from "../services/agent-matcher/openrouter.js";
import { callPollinations } from "../services/agent-matcher/pollinations.js";
import { formatProviderDiagnosticReason, providerSkippedDiagnostic, providerSuccessDiagnostic, toProviderFailureDiagnostic, } from "../services/agent-matcher/provider-diagnostics.js";
import { validateProviderOutput } from "../services/agent-matcher/validate.js";
const fixedNow = new Date("2026-01-01T00:00:00.000Z");
const diagnosticProfiles = [
    {
        id: "00000000-0000-4000-8000-000000000001",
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
        endpointUrl: null,
        a2aCardJson: { schema: "diagnostic-agent-card-v1", name: "Cozmio Desktop Agent" },
        source: "diagnostic_fixture",
        createdAt: fixedNow,
        updatedAt: fixedNow,
    },
    {
        id: "00000000-0000-4000-8000-000000000002",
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
        endpointUrl: null,
        a2aCardJson: { schema: "diagnostic-agent-card-v1", name: "Claude Code Executor" },
        source: "diagnostic_fixture",
        createdAt: fixedNow,
        updatedAt: fixedNow,
    },
    {
        id: "00000000-0000-4000-8000-000000000003",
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
        endpointUrl: null,
        a2aCardJson: { schema: "diagnostic-agent-card-v1", name: "Research Scout" },
        source: "diagnostic_fixture",
        createdAt: fixedNow,
        updatedAt: fixedNow,
    },
    {
        id: "00000000-0000-4000-8000-000000000004",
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
        endpointUrl: null,
        a2aCardJson: { schema: "diagnostic-agent-card-v1", name: "Design Relay" },
        source: "diagnostic_fixture",
        createdAt: fixedNow,
        updatedAt: fixedNow,
    },
];
function readArg(name) {
    const index = process.argv.indexOf(name);
    if (index < 0)
        return undefined;
    return process.argv[index + 1];
}
function hasFlag(name) {
    return process.argv.includes(name);
}
function requestHash(value) {
    return createHash("sha256").update(value).digest("hex");
}
function toProfileSummary(profile) {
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
function selectedProviders() {
    const provider = readArg("--provider") ?? "all";
    if (provider === "openrouter")
        return ["openrouter"];
    if (provider === "pollinations")
        return ["pollinations"];
    if (provider === "all")
        return ["openrouter", "pollinations"];
    throw new Error("Use --provider openrouter, --provider pollinations, or --provider all");
}
function modelFor(provider) {
    return provider === "openrouter" ? process.env.OPENROUTER_MODEL || "openrouter/free" : process.env.POLLINATIONS_MODEL || "openai";
}
function skipDiagnostic(provider) {
    if (provider === "openrouter" && !process.env.OPENROUTER_API_KEY) {
        return providerSkippedDiagnostic({ provider, model: modelFor(provider), code: "api_key_missing" });
    }
    if (provider === "pollinations" && process.env.POLLINATIONS_AGENT_MATCH_ENABLED !== "true") {
        return providerSkippedDiagnostic({ provider, model: modelFor(provider), code: "not_enabled" });
    }
    return null;
}
async function runProvider(provider, input) {
    const skipped = skipDiagnostic(provider);
    if (skipped)
        return skipped;
    let rawResult = null;
    const startedAt = Date.now();
    try {
        rawResult = provider === "openrouter" ? await callOpenRouter(input) : await callPollinations(input);
        const validated = validateProviderOutput({
            rawOutput: rawResult.rawOutput,
            profiles: diagnosticProfiles,
            maxCandidates: input.maxCandidates,
        });
        return providerSuccessDiagnostic(rawResult, validated);
    }
    catch (error) {
        return toProviderFailureDiagnostic(error, {
            provider: rawResult?.provider ?? provider,
            model: rawResult?.model ?? modelFor(provider),
            latencyMs: rawResult?.latencyMs ?? Date.now() - startedAt,
            requestId: rawResult?.requestId,
            responseBytes: rawResult?.responseBytes,
        });
    }
}
async function main() {
    const requestText = readArg("--request") ?? "I need help debugging a TypeScript API route, improving diagnostics, and running focused checks.";
    const maxCandidates = Number(readArg("--max-candidates") ?? 3);
    const locale = readArg("--locale") ?? "en-US";
    const input = {
        requestText,
        locale,
        maxCandidates,
        profileSummaries: diagnosticProfiles.map(toProfileSummary),
    };
    const diagnostics = await Promise.all(selectedProviders().map((provider) => runProvider(provider, input)));
    const providerReports = diagnostics.map((diagnostic) => ({
        ...diagnostic,
        reason: formatProviderDiagnosticReason(diagnostic),
    }));
    const successCount = diagnostics.filter((diagnostic) => diagnostic.status === "success").length;
    const errorCount = diagnostics.filter((diagnostic) => diagnostic.status === "error").length;
    const skippedCount = diagnostics.filter((diagnostic) => diagnostic.status === "skipped").length;
    const ok = successCount > 0 && errorCount === 0;
    const allSkipped = skippedCount === diagnostics.length;
    const allowSkipped = hasFlag("--allow-skipped");
    console.log(JSON.stringify({
        ok,
        generatedAt: new Date().toISOString(),
        localFallback: false,
        fallbackInvoked: false,
        input: {
            requestHash: requestHash(requestText),
            requestLength: requestText.length,
            locale,
            maxCandidates,
            profileCount: diagnosticProfiles.length,
            profileSlugs: diagnosticProfiles.map((profile) => profile.slug),
        },
        providers: providerReports,
    }, null, 2));
    process.exitCode = ok || (allowSkipped && allSkipped) ? 0 : 1;
}
main().catch((error) => {
    console.error(JSON.stringify({
        ok: false,
        error: {
            code: "diagnostic_script_failed",
            message: error instanceof Error ? error.message : String(error),
        },
    }));
    process.exitCode = 1;
});
//# sourceMappingURL=diagnose-agent-matcher-provider.js.map