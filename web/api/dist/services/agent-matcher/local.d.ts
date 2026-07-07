import type { AgentProfile } from "../agent-profiles.js";
import type { AgentMatchResult } from "./types.js";
export declare function createLocalMatch(params: {
    requestText: string;
    profiles: AgentProfile[];
    maxCandidates: number;
    fallbackReason: string;
}): AgentMatchResult;
//# sourceMappingURL=local.d.ts.map