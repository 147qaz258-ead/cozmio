import type { ReactElement } from "react";
import { useState } from "react";
import { ChevronDown, ChevronRight, Brain } from "lucide-react";
import type { ThinkingBlock } from "@/stores";

/**
 * Props for the ChatThinkingBlock component.
 */
interface ChatThinkingBlockProps {
  readonly block: ThinkingBlock;
}

/**
 * ChatThinkingBlock renders an extended thinking block from the model.
 *
 * Thinking blocks are collapsed by default (they can be very long).
 * Users can expand them to see the model's reasoning. The collapsed
 * state shows a brain icon with a preview of the first line.
 */
function ChatThinkingBlock({ block }: ChatThinkingBlockProps): ReactElement {
  const [expanded, setExpanded] = useState(false);
  const preview = block.text.split("\n")[0]?.trim() ?? "";
  const lineCount = block.text.split("\n").length;

  return (
    <div className="my-1.5 rounded-[var(--radius-sm)] border border-border bg-warm-50 p-2.5">
      <button
        type="button"
        className="flex w-full items-center gap-2 text-left"
        onClick={() => setExpanded((prev) => !prev)}
        aria-expanded={expanded}
      >
        {expanded ? (
          <ChevronDown className="h-3.5 w-3.5 shrink-0 text-fg-tertiary" />
        ) : (
          <ChevronRight className="h-3.5 w-3.5 shrink-0 text-fg-tertiary" />
        )}
        <Brain className="h-3.5 w-3.5 shrink-0 text-fg-tertiary" />
        <span className="text-xs font-medium text-fg-tertiary">
          思考过程
          {!expanded && preview && (
            <span className="ml-2 font-normal text-fg-muted">
              {preview.slice(0, 80)}
              {preview.length > 80 ? "..." : ""}
            </span>
          )}
        </span>
        <span className="ml-auto text-xs text-fg-muted">
          {lineCount} 行
        </span>
      </button>
      {expanded && (
        <pre className="mt-2 overflow-x-auto whitespace-pre-wrap break-words pl-5.5 font-mono text-xs text-fg-tertiary">
          {block.text}
        </pre>
      )}
    </div>
  );
}

export { ChatThinkingBlock };
