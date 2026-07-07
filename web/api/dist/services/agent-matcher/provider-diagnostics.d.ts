import type { ProviderDiagnostic, ProviderRawResult, ProviderValidationResult } from "./types.js";
export declare class ProviderCallError extends Error {
    readonly diagnostic: ProviderDiagnostic;
    constructor(diagnostic: Omit<ProviderDiagnostic, "status">);
}
export declare function byteLength(value: string): number;
export declare function providerSkippedDiagnostic(params: {
    provider: string;
    model: string;
    code: string;
}): ProviderDiagnostic;
export declare function providerSuccessDiagnostic(rawResult: ProviderRawResult, validated: ProviderValidationResult): ProviderDiagnostic;
export declare function toProviderFailureDiagnostic(error: unknown, fallback: {
    provider: string;
    model: string;
    latencyMs?: number;
    requestId?: string;
    responseBytes?: number;
}): ProviderDiagnostic;
export declare function formatProviderDiagnosticReason(diagnostic: ProviderDiagnostic): string;
//# sourceMappingURL=provider-diagnostics.d.ts.map