import { CozBadge, CozCard, CozSection } from "./Primitives";
import type { JournalEntry } from "@/lib/journal";

/* ──────────────────────────────────────────────────────────────
   JournalCard — full entry display for the journal feed page
   ────────────────────────────────────────────────────────────── */

interface JournalCardProps {
  readonly entry: JournalEntry;
}

function sanitizeHtml(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

/** Convert simple markdown to HTML without external deps. */
function basicMarkdownToHtml(md: string): string {
  let html = sanitizeHtml(md);

  // Headers: ### → h3, ## → h2, # → h1
  html = html.replace(/^### (.+)$/gm, "<h3>$1</h3>");
  html = html.replace(/^## (.+)$/gm, "<h2>$1</h2>");
  html = html.replace(/^# (.+)$/gm, "<h1>$1</h1>");

  // Bold: **text**
  html = html.replace(/\*\*(.+?)\*\*/g, "<strong>$1</strong>");
  // Italic: *text*
  html = html.replace(/\*(.+?)\*/g, "<em>$1</em>");

  // Inline code: `text`
  html = html.replace(/`([^`]+)`/g, "<code>$1</code>");

  // Links: [text](url)
  html = html.replace(
    /\[([^\]]+)\]\(([^)]+)\)/g,
    '<a href="$2" target="_blank" rel="noreferrer">$1</a>',
  );

  // Unordered list items: - text
  html = html.replace(/^- (.+)$/gm, "<li>$1</li>");
  // Wrap consecutive <li> in <ul>
  html = html.replace(
    /((?:<li>.*<\/li>\n?)+)/g,
    "<ul>$1</ul>",
  );

  // Paragraphs: double newline
  html = html.replace(/\n{2,}/g, "</p><p>");
  // Single newline → <br />
  html = html.replace(/\n/g, "<br />");

  // Wrap in paragraph if not starting with a block element
  if (!html.startsWith("<h") && !html.startsWith("<ul")) {
    html = `<p>${html}</p>`;
  }

  return html;
}

export function JournalCard({ entry }: JournalCardProps) {
  const htmlContent = basicMarkdownToHtml(entry.content);

  return (
    <CozSection>
      <div id={`day-${entry.day}`}>
        <CozCard className="p-8">
          <div className="mb-5 flex items-center gap-4">
            <CozBadge>
              Day {entry.day} &middot; {entry.date}
            </CozBadge>
          </div>
          <h2 className="text-2xl font-bold text-[#151515]">
            {entry.title}
          </h2>
          <p className="mt-2 text-sm text-[#625b54]">{entry.summary}</p>
          <div
            className="article-body mt-6"
            dangerouslySetInnerHTML={{ __html: htmlContent }}
          />
        </CozCard>
      </div>
    </CozSection>
  );
}
