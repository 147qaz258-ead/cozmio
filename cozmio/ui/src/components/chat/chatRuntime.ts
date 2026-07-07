import type { ContentBlock } from "@/stores";

interface RawChunk {
  readonly kind: string;
  readonly raw?: string;
  readonly name?: string;
  readonly args_json?: string;
  readonly response_json?: string;
  readonly error_kind?: string;
  readonly error?: string;
  readonly attempt?: number;
  readonly max_retries?: number;
  readonly wait_secs?: number;
}

export interface RecallChatReply {
  readonly run_id: string;
  readonly chunks: readonly RawChunk[];
  readonly abstained: boolean;
  readonly no_evidence_warning: boolean;
  readonly steps_used: number;
  readonly diagnostics: readonly string[];
}

function makeClientId(prefix: string): string {
  const raw =
    typeof crypto !== "undefined" && crypto.randomUUID
      ? crypto.randomUUID()
      : `${Date.now()}-${Math.random().toString(36).slice(2, 9)}`;
  return `${prefix}_${raw.replace(/[^A-Za-z0-9_-]/g, "_")}`;
}

function titleFromText(text: string): string {
  const compact = text.replace(/\s+/g, " ").trim();
  return compact.length > 24 ? `${compact.slice(0, 24)}...` : compact || "新任务";
}

function blocksFromRawChunks(chunks: readonly RawChunk[]): ContentBlock[] {
  const blocks: ContentBlock[] = [];
  let text = "";
  let thinking = "";
  const pendingToolIds = new Map<string, string[]>();

  function flushText(): void {
    if (text) {
      blocks.push({ type: "text", text });
      text = "";
    }
  }

  function flushThinking(): void {
    if (thinking) {
      blocks.push({ type: "thinking", text: thinking });
      thinking = "";
    }
  }

  function flushModelOutput(): void {
    flushText();
    flushThinking();
  }

  for (const chunk of chunks) {
    switch (chunk.kind) {
      case "content_delta":
        flushThinking();
        text += chunk.raw ?? "";
        break;
      case "thinking_delta":
        flushText();
        thinking += chunk.raw ?? "";
        break;
      case "tool_call_started":
        flushModelOutput();
        {
          const name = chunk.name ?? "tool";
          const id = `${name}-${blocks.length}`;
          const ids = pendingToolIds.get(name) ?? [];
          ids.push(id);
          pendingToolIds.set(name, ids);
          blocks.push({
            type: "tool_use",
            id,
            name,
            input: parseToolInput(chunk.args_json),
          });
        }
        break;
      case "tool_call_returned":
        flushModelOutput();
        {
          const name = chunk.name ?? "tool";
          const ids = pendingToolIds.get(name) ?? [];
          const toolUseId = ids.shift() ?? `${name}-${blocks.length}`;
          if (ids.length > 0) {
            pendingToolIds.set(name, ids);
          } else {
            pendingToolIds.delete(name);
          }
          blocks.push({
            type: "tool_result",
            toolUseId,
            content: chunk.response_json ?? "",
            isError: responseLooksLikeError(chunk.response_json),
          });
        }
        break;
      case "error":
        flushModelOutput();
        blocks.push(apiErrorBlockFromRaw(chunk.raw ?? "", chunk.error_kind ?? "unknown"));
        break;
      default:
        break;
    }
  }

  flushModelOutput();
  return blocks.length > 0 ? blocks : [{ type: "text", text: "" }];
}

function blocksFromUnknownError(error: unknown): ContentBlock[] {
  return [apiErrorBlockFromRaw(errorMessage(error), "invoke_error")];
}

function blocksFromNoProgressTimeout(timeoutMs: number, elapsedMs: number): ContentBlock[] {
  const raw = [
    "kind=ui_no_progress_timeout",
    `timeout_ms=${timeoutMs}`,
    `elapsed_ms=${elapsedMs}`,
  ].join("\n");
  return [apiErrorBlockFromRaw(raw, "ui_no_progress_timeout")];
}

function apiErrorBlockFromRaw(raw: string, errorKind: string): ContentBlock {
  const fields = parseMechanicalFields(raw);
  const statusCode = parseStatusCode(raw, fields);
  const endpoint = fields.url ?? fields.endpoint ?? extractUrl(raw);
  const model = fields.model;
  const body = fields.body ?? fields.error ?? parseLegacyBody(raw);
  return {
    type: "api_error",
    errorKind: fields.kind ?? errorKind,
    raw: raw || errorKind,
    ...(statusCode ? { statusCode } : {}),
    ...(endpoint ? { endpoint } : {}),
    ...(model ? { model } : {}),
    ...(body ? { body } : {}),
  };
}

function parseMechanicalFields(raw: string): Record<string, string> {
  const fields: Record<string, string> = {};
  for (const line of raw.split(/\r?\n/)) {
    const match = /^([A-Za-z0-9_.-]+)=(.*)$/.exec(line.trim());
    if (!match) continue;
    fields[match[1]] = match[2];
  }
  return fields;
}

function parseStatusCode(raw: string, fields: Record<string, string>): number | undefined {
  const fieldStatus = Number(fields.status ?? fields.status_code);
  if (Number.isInteger(fieldStatus) && fieldStatus >= 100 && fieldStatus <= 599) {
    return fieldStatus;
  }
  const firstLine = raw.trimStart().split(/\r?\n/, 1)[0]?.trim();
  if (firstLine && /^\d{3}$/.test(firstLine)) {
    return Number(firstLine);
  }
  return undefined;
}

function parseLegacyBody(raw: string): string | undefined {
  const lines = raw.split(/\r?\n/);
  if (lines.length > 1 && /^\d{3}$/.test(lines[0].trim())) {
    return lines.slice(1).join("\n").trim() || undefined;
  }
  return undefined;
}

function extractUrl(raw: string): string | undefined {
  const parenUrl = raw.match(/\((https?:\/\/[^)]+)\)/);
  if (parenUrl) return parenUrl[1];
  const plainUrl = raw.match(/https?:\/\/\S+/);
  return plainUrl?.[0].replace(/[),.;]+$/, "");
}

function errorMessage(error: unknown): string {
  if (error instanceof Error) {
    return error.message;
  }
  return String(error);
}

function responseLooksLikeError(value: string | undefined): boolean {
  if (!value) return false;
  try {
    const parsed: unknown = JSON.parse(value);
    if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
      const obj = parsed as Record<string, unknown>;
      return typeof obj.error === "string" || obj.ok === false;
    }
  } catch {
    return /"error"\s*:/.test(value);
  }
  return false;
}

function parseToolInput(value: string | undefined): Record<string, unknown> {
  if (!value) return {};
  try {
    const parsed: unknown = JSON.parse(value);
    if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
      return parsed as Record<string, unknown>;
    }
  } catch {
    return { raw: value };
  }
  return { raw: value };
}

export {
  blocksFromRawChunks,
  blocksFromNoProgressTimeout,
  blocksFromUnknownError,
  makeClientId,
  titleFromText,
};
export type { RawChunk };
