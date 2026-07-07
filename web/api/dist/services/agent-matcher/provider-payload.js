const OUTPUT_SCHEMA = {
    summary: "string",
    candidates: [
        {
            agent_slug: "string",
            rank: 1,
            confidence: "high | medium | low",
            why: "string",
            best_for: ["string"],
            limits: ["string"],
            next_action: "create_task | view_profile | ask_followup",
        },
    ],
    followup_question: "string or null",
};
export function buildProviderMessages(input) {
    return [
        {
            role: "system",
            content: "Rank the supplied agent profile summaries for the request. Return strict JSON only, with no markdown, matching this schema: " +
                JSON.stringify(OUTPUT_SCHEMA),
        },
        {
            role: "user",
            content: JSON.stringify({
                user_request: input.requestText,
                locale: input.locale,
                max_candidates: input.maxCandidates,
                agent_profile_summaries: input.profileSummaries.map((profile) => ({
                    slug: profile.slug,
                    name: profile.name,
                    summary: profile.summary,
                    category: profile.category,
                    tags: profile.tags,
                    capabilities: profile.capabilities,
                    limitations: profile.limitations,
                    example_tasks: profile.exampleTasks,
                    source: profile.source,
                })),
            }),
        },
    ];
}
//# sourceMappingURL=provider-payload.js.map