import type { ReactElement } from "react";
import { useChatStore, type ChatMessage as ChatMessageType, type ContentBlock } from "@/stores";
import { ChatTextBlock } from "./ChatTextBlock";
import { ChatToolUseBlock } from "./ChatToolUseBlock";
import { ChatToolResultBlock } from "./ChatToolResultBlock";
import { ChatThinkingBlock } from "./ChatThinkingBlock";
import { ChatApiErrorBlock } from "./ChatApiErrorBlock";

/**
 * Props for the ChatMessage component.
 */
interface ChatMessageProps {
  readonly message: ChatMessageType;
}

/**
 * Map a role to the alignment and styling for a message bubble.
 */
function roleStyles(role: ChatMessageType["role"]): {
  readonly containerClass: string;
  readonly bubbleClass: string;
} {
  switch (role) {
    case "user":
      return {
        containerClass: "flex justify-end",
        bubbleClass:
          "bg-primary text-white rounded-[var(--radius-md)] rounded-br-[var(--radius-xs)] px-4 py-2.5 max-w-[85%]",
      };
    case "assistant":
      return {
        containerClass: "flex justify-start",
        bubbleClass:
          "bg-surface border border-border rounded-[var(--radius-md)] rounded-bl-[var(--radius-xs)] px-4 py-2.5",
      };
    case "system":
      return {
        containerClass: "flex justify-center",
        bubbleClass:
          "bg-warm-100 text-fg-tertiary text-xs rounded-[var(--radius-sm)] px-3 py-1.5",
      };
  }
}

/**
 * Render a single content block based on its type.
 */
function renderBlock(block: ContentBlock, index: number): ReactElement {
  switch (block.type) {
    case "text":
      return <ChatTextBlock key={index} block={block} />;
    case "tool_use":
      return <ChatToolUseBlock key={index} block={block} />;
    case "tool_result":
      return <ChatToolResultBlock key={index} block={block} />;
    case "thinking":
      return <ChatThinkingBlock key={index} block={block} />;
    case "api_error":
      return <ChatApiErrorBlock key={index} block={block} />;
  }
}

function AssistantPendingIndicator(): ReactElement {
  return (
    <div className="flex items-center gap-2 text-sm text-fg-tertiary">
      <span>正在思考</span>
      <span className="flex items-center gap-1" aria-hidden="true">
        <span className="h-1.5 w-1.5 animate-bounce rounded-full bg-primary/70 [animation-delay:-0.24s]" />
        <span className="h-1.5 w-1.5 animate-bounce rounded-full bg-primary/70 [animation-delay:-0.12s]" />
        <span className="h-1.5 w-1.5 animate-bounce rounded-full bg-primary/70" />
      </span>
    </div>
  );
}

/**
 * ChatMessage renders a single message in the conversation.
 *
 * Design decisions:
 * - User messages align right with primary (terracotta) background
 * - Assistant messages align left with surface background
 * - System messages center with muted styling
 * - Content blocks are rendered sequentially within each message,
 *   supporting multi-block messages (text + tool calls, etc.)
 */
function ChatMessage({ message }: ChatMessageProps): ReactElement {
  const isStreaming = useChatStore((s) => s.isStreaming);
  const messages = useChatStore((s) => s.messages);
  const lastMessage = messages[messages.length - 1];
  const isLastAssistantMessage =
    message.role === "assistant" && isStreaming && lastMessage?.id === message.id;
  const styles = roleStyles(message.role);

  if (message.role === "assistant") {
    const textBlocks = message.content.filter(
      (block): block is Extract<ContentBlock, { type: "text" }> =>
        block.type === "text" && block.text.trim().length > 0,
    );
    const detailBlocks = message.content.filter((block) => block.type !== "text");
    const isPending = isLastAssistantMessage && textBlocks.length === 0 && detailBlocks.length === 0;

    return (
      <div className="flex justify-start">
        <div className="max-w-[85%] space-y-2">
          {(textBlocks.length > 0 || isPending) && (
            <div className={styles.bubbleClass}>
              {isPending ? (
                <AssistantPendingIndicator />
              ) : (
                <>
                  {textBlocks.map((block, index) => renderBlock(block, index))}
                  {isLastAssistantMessage && (
                    <span className="ml-1 inline-block h-4 w-1.5 animate-pulse rounded-sm bg-primary" />
                  )}
                </>
              )}
            </div>
          )}
          {detailBlocks.length > 0 && (
            <div className="space-y-1">
              {detailBlocks.map((block, index) => renderBlock(block, index))}
            </div>
          )}
        </div>
      </div>
    );
  }

  return (
    <div className={styles.containerClass}>
      <div className={styles.bubbleClass}>
        {message.content.map((block, index) => renderBlock(block, index))}
        {isLastAssistantMessage && (
          <span className="ml-1 inline-block h-4 w-1.5 animate-pulse rounded-sm bg-primary" />
        )}
      </div>
    </div>
  );
}

export { ChatMessage };
