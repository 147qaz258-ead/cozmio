import { buildProviderMessages } from "./provider-payload.js";
import { byteLength, ProviderCallError } from "./provider-diagnostics.js";
const OPENROUTER_URL = "https://openrouter.ai/api/v1/chat/completions";
function readContent(responseJson, model, facts) {
    const root = responseJson;
    const content = root.choices?.[0]?.message?.content;
    if (typeof content === "string" && content.trim().length > 0)
        return content;
    const errorMessage = root.error?.message;
    if (typeof errorMessage === "string") {
        throw new ProviderCallError({
            provider: "openrouter",
            model,
            code: "provider_error_response",
            stage: "response",
            retryable: false,
            ...facts,
        });
    }
    throw new ProviderCallError({
        provider: "openrouter",
        model,
        code: "empty_content",
        stage: "response",
        retryable: false,
        ...facts,
    });
}
export async function callOpenRouter(input) {
    const apiKey = process.env.OPENROUTER_API_KEY;
    if (!apiKey) {
        throw new ProviderCallError({
            provider: "openrouter",
            model: process.env.OPENROUTER_MODEL || "openrouter/free",
            code: "api_key_missing",
            stage: "configuration",
            retryable: false,
        });
    }
    const model = process.env.OPENROUTER_MODEL || "openrouter/free";
    const startedAt = Date.now();
    const controller = new AbortController();
    const timeout = setTimeout(() => controller.abort(), Number(process.env.OPENROUTER_TIMEOUT_MS || 12000));
    try {
        const response = await fetch(OPENROUTER_URL, {
            method: "POST",
            signal: controller.signal,
            headers: {
                Authorization: `Bearer ${apiKey}`,
                "Content-Type": "application/json",
                "HTTP-Referer": process.env.PUBLIC_SITE_URL || "https://cozmio.net",
                "X-Title": "Cozmio Agent Finder",
            },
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
                provider: "openrouter",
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
                provider: "openrouter",
                model,
                code: "response_not_json",
                stage: "response",
                retryable: false,
                ...facts,
            });
        }
        const content = readContent(json, model, facts);
        return {
            provider: "openrouter",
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
            provider: "openrouter",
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
//# sourceMappingURL=openrouter.js.map