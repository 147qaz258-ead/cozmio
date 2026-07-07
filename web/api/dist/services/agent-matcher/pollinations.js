import { buildProviderMessages } from "./provider-payload.js";
import { byteLength, ProviderCallError } from "./provider-diagnostics.js";
const POLLINATIONS_OPENAI_URL = "https://text.pollinations.ai/openai";
function readContent(responseJson, model, facts) {
    const root = responseJson;
    const content = root.choices?.[0]?.message?.content;
    if (typeof content === "string" && content.trim().length > 0)
        return content;
    const errorMessage = root.error?.message;
    if (typeof errorMessage === "string") {
        throw new ProviderCallError({
            provider: "pollinations",
            model,
            code: "provider_error_response",
            stage: "response",
            retryable: false,
            ...facts,
        });
    }
    throw new ProviderCallError({
        provider: "pollinations",
        model,
        code: "empty_content",
        stage: "response",
        retryable: false,
        ...facts,
    });
}
export async function callPollinations(input) {
    if (process.env.POLLINATIONS_AGENT_MATCH_ENABLED !== "true") {
        throw new ProviderCallError({
            provider: "pollinations",
            model: process.env.POLLINATIONS_MODEL || "openai",
            code: "not_enabled",
            stage: "configuration",
            retryable: false,
        });
    }
    const model = process.env.POLLINATIONS_MODEL || "openai";
    const endpoint = process.env.POLLINATIONS_TEXT_ENDPOINT || POLLINATIONS_OPENAI_URL;
    const startedAt = Date.now();
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), Number(process.env.POLLINATIONS_TIMEOUT_MS || 12000));
    try {
        const response = await fetch(endpoint, {
            method: "POST",
            signal: controller.signal,
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({
                model,
                messages: buildProviderMessages(input),
                temperature: 0.2,
            }),
        });
        const rawText = await response.text();
        const facts = {
            latencyMs: Date.now() - startedAt,
            requestId: response.headers.get("x-request-id") ?? undefined,
            responseBytes: byteLength(rawText),
        };
        if (!response.ok) {
            throw new ProviderCallError({
                provider: "pollinations",
                model,
                code: `http_${response.status}`,
                stage: "http",
                retryable: response.status === 429 || response.status >= 500,
                httpStatus: response.status,
                ...facts,
            });
        }
        let json;
        try {
            json = JSON.parse(rawText);
        }
        catch {
            throw new ProviderCallError({
                provider: "pollinations",
                model,
                code: "response_not_json",
                stage: "response",
                retryable: false,
                ...facts,
            });
        }
        const content = readContent(json, model, facts);
        return {
            provider: "pollinations",
            model,
            rawOutput: content,
            latencyMs: facts.latencyMs,
            requestId: facts.requestId,
            responseBytes: facts.responseBytes,
        };
    }
    catch (error) {
        if (error instanceof ProviderCallError)
            throw error;
        throw new ProviderCallError({
            provider: "pollinations",
            model,
            code: error instanceof Error && error.name === "AbortError" ? "request_timeout" : "request_failed",
            stage: "request",
            retryable: true,
            latencyMs: Date.now() - startedAt,
        });
    }
    finally {
        clearTimeout(timeout);
    }
}
//# sourceMappingURL=pollinations.js.map