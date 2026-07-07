import type { ReactElement } from "react";
import Markdown from "react-markdown";
import type { TextBlock } from "@/stores";

/**
 * Props for the ChatTextBlock component.
 */
interface ChatTextBlockProps {
  readonly block: TextBlock;
}

/**
 * ChatTextBlock renders a text content block with Markdown support.
 *
 * Uses react-markdown for rich text rendering inside message bubbles.
 * The prose styling is minimal to keep the warm-paper feel.
 */
function ChatTextBlock({ block }: ChatTextBlockProps): ReactElement {
  if (!block.text.trim()) {
    return <div className="h-2" />;
  }

  return (
    <div className="chat-text-block prose-warm text-sm leading-relaxed">
      <Markdown>{block.text}</Markdown>
    </div>
  );
}

export { ChatTextBlock };
