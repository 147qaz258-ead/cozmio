import type { ReactElement } from "react";
import { useRef, useEffect } from "react";
import { useChatStore } from "@/stores";
import { ChatMessage } from "./ChatMessage";

interface MessageListProps {
  readonly onExampleSelect?: (text: string) => void;
}

/**
 * MessageList renders the scrollable list of chat messages.
 *
 * Automatically scrolls to the bottom when new messages arrive,
 * unless the user has scrolled up (sticky-bottom behavior).
 */
function MessageList({ onExampleSelect }: MessageListProps): ReactElement {
  const messages = useChatStore((s) => s.messages);
  const isStreaming = useChatStore((s) => s.isStreaming);
  const containerRef = useRef<HTMLDivElement>(null);
  const shouldAutoScrollRef = useRef(true);

  /**
   * Check if the user is near the bottom of the message list.
   * If so, auto-scroll is enabled. If they've scrolled up,
   * we don't force them back down.
   */
  function handleScroll(): void {
    const container = containerRef.current;
    if (!container) return;

    const threshold = 80;
    const distanceFromBottom =
      container.scrollHeight - container.scrollTop - container.clientHeight;
    shouldAutoScrollRef.current = distanceFromBottom < threshold;
  }

  /**
   * Scroll to the bottom when new messages arrive or streaming updates.
   */
  useEffect(() => {
    if (!shouldAutoScrollRef.current) return;

    const container = containerRef.current;
    if (!container) return;

    container.scrollTop = container.scrollHeight;
  }, [messages, isStreaming]);

  if (messages.length === 0) {
    const EXAMPLES = [
      "今天浏览了哪些网页？",
      "上次的代码审查结果是什么？",
      "帮我找一下上周提到的那个 API",
    ];
    return (
      <div className="flex flex-1 flex-col items-center justify-center gap-4 px-6">
        <div className="flex h-14 w-14 items-center justify-center rounded-[var(--radius-lg)] bg-primary-soft">
          <span className="text-2xl text-primary">C</span>
        </div>
        <p className="text-sm font-medium text-fg-secondary">
          询问你看到的屏幕内容
        </p>
        <div className="flex flex-col gap-2">
          {EXAMPLES.map((text) => (
            <button
              key={text}
              type="button"
              className="rounded-[var(--radius-sm)] border border-border bg-surface px-4 py-2.5 text-sm text-fg-secondary text-left transition-colors hover:bg-warm-200 hover:border-warm-400"
              onClick={() => onExampleSelect?.(text)}
            >
              {text}
            </button>
          ))}
        </div>
      </div>
    );
  }

  return (
    <div
      ref={containerRef}
      className="flex-1 overflow-y-auto px-4 py-4"
      onScroll={handleScroll}
    >
      <div className="mx-auto max-w-3xl space-y-3">
        {messages.map((message) => (
          <ChatMessage key={message.id} message={message} />
        ))}
      </div>
    </div>
  );
}

export { MessageList };
