import type { ReactElement } from "react";
import { Wrench } from "lucide-react";
import type { ToolUseBlock } from "@/stores";

/**
 * Props for the ChatToolUseBlock component.
 */
interface ChatToolUseBlockProps {
  readonly block: ToolUseBlock;
}

/**
 * Display name formatter for common tool names.
 * Strips known prefixes and applies title case for readability.
 */
function formatToolName(name: string): string {
  // Common Claude Code tool name patterns
  const readableNames: Record<string, string> = {
    Read: "Read File",
    Write: "Write File",
    Edit: "Edit File",
    Bash: "Run Command",
    Glob: "Search Files",
    Grep: "Search Content",
    ListDir: "List Directory",
    WebFetch: "Fetch URL",
    NotebookEdit: "Edit Notebook",
  };

  return readableNames[name] ?? name.replace(/_/g, " ").replace(/\b\w/g, (c) => c.toUpperCase());
}

/**
 * ChatToolUseBlock renders a tool invocation block.
 *
 * Shows the tool name with a wrench icon and a collapsed preview
 * of the tool input parameters. The design uses a subtle indented
 * block with a left border accent to distinguish tool calls from
 * regular text.
 */
function ChatToolUseBlock({ block }: ChatToolUseBlockProps): ReactElement {
  const displayName = formatToolName(block.name);
  const inputKeys = Object.keys(block.input);

  return (
    <div className="my-1.5 rounded-[var(--radius-sm)] border border-border bg-warm-50 p-2.5">
      <div className="flex items-center gap-2">
        <Wrench className="h-3.5 w-3.5 shrink-0 text-primary" />
        <span className="text-xs font-semibold text-primary">
          {displayName}
        </span>
      </div>
      {inputKeys.length > 0 && (
        <div className="mt-1.5 space-y-0.5 pl-5.5">
          {inputKeys.slice(0, 3).map((key) => (
            <div key={key} className="text-xs text-fg-tertiary">
              <span className="font-medium text-fg-secondary">{key}</span>
              {": "}
              <span className="truncate">
                {truncateValue(String(block.input[key] ?? ""))}
              </span>
            </div>
          ))}
          {inputKeys.length > 3 && (
            <div className="text-xs text-fg-muted">
              +{inputKeys.length - 3} more
            </div>
          )}
        </div>
      )}
    </div>
  );
}

/**
 * Truncate a value string for display in the tool preview.
 */
function truncateValue(value: string): string {
  const MAX_LENGTH = 60;
  if (value.length <= MAX_LENGTH) return value;
  return value.slice(0, MAX_LENGTH) + "...";
}

export { ChatToolUseBlock };
