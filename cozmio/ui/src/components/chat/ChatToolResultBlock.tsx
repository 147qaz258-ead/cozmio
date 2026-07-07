import type { ReactElement } from "react";
import { CheckCircle, XCircle } from "lucide-react";
import type { ToolResultBlock } from "@/stores";

/**
 * Props for the ChatToolResultBlock component.
 */
interface ChatToolResultBlockProps {
  readonly block: ToolResultBlock;
}

/**
 * ChatToolResultBlock renders the output of a tool invocation.
 *
 * For successful results, shows a green check with the output in a
 * collapsible code-style block. For errors, shows a red X with the
 * error message.
 */
function ChatToolResultBlock({ block }: ChatToolResultBlockProps): ReactElement {
  const icon = block.isError ? (
    <XCircle className="h-3.5 w-3.5 shrink-0 text-danger" />
  ) : (
    <CheckCircle className="h-3.5 w-3.5 shrink-0 text-success" />
  );

  const borderColor = block.isError
    ? "border-l-2 border-l-danger/40"
    : "border-l-2 border-l-success/40";

  return (
    <div className={`my-1 rounded-md bg-warm-50 p-2.5 ${borderColor}`}>
      <div className="flex items-center gap-2">
        {icon}
        <span className="text-xs font-medium text-fg-secondary">
          {block.isError ? "Error" : "Result"}
        </span>
      </div>
      {block.content && (
        <pre className="mt-1.5 overflow-x-auto whitespace-pre-wrap break-words pl-5.5 font-mono text-xs text-fg-secondary">
          {truncateResult(block.content)}
        </pre>
      )}
    </div>
  );
}

/**
 * Truncate tool result output for display.
 * Long outputs are cut off with an ellipsis indicator.
 */
function truncateResult(content: string): string {
  const MAX_LINES = 12;
  const MAX_CHARS = 2000;
  const lines = content.split("\n");

  if (lines.length > MAX_LINES) {
    return lines.slice(0, MAX_LINES).join("\n") + "\n...";
  }

  if (content.length > MAX_CHARS) {
    return content.slice(0, MAX_CHARS) + "...";
  }

  return content;
}

export { ChatToolResultBlock };
