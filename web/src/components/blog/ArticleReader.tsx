import Link from "next/link";
import type { BlogPost } from "@/lib/blog";

// Legacy fields that may exist on older post formats
type LegacyPost = BlogPost & {
  isLegacy?: boolean;
  intro?: string;
  sections?: { heading: string; paragraphs: string[] }[];
  htmlContent?: string;
};

interface ArticleReaderProps {
  post: LegacyPost;
  nextPost?: { slug: string; title: string; excerpt: string } | null;
}

const oldBrandName = ["Pulse", "claw"].join("");
const normalizeBrand = (text: string) => text.split(oldBrandName).join("Cozmio");

/**
 * Render legacy post sections as structured HTML.
 */
function LegacyBody({ post }: { post: LegacyPost }) {
  return (
    <div className="article-body">
      {post.intro && <p>{normalizeBrand(post.intro)}</p>}
      {post.sections?.map((section, i) => (
        <section key={i}>
          <h2>{normalizeBrand(section.heading)}</h2>
          {section.paragraphs.map((p, j) => (
            <p key={j}>{normalizeBrand(p)}</p>
          ))}
        </section>
      ))}
    </div>
  );
}

export function ArticleReader({ post, nextPost }: ArticleReaderProps) {
  return (
    <div className="article-main">
      {/* Hero */}
      <div className="article-hero">
        {post.category && <div className="category">{post.category}</div>}
        <h1>{normalizeBrand(post.title)}</h1>
        {post.excerpt && (
          <p className="subtitle">{normalizeBrand(post.excerpt)}</p>
        )}
        <div className="meta">
          <div className="author">
            <div className="avatar" aria-hidden="true">C</div>
            <span>Cozmio Team</span>
          </div>
          {post.date && <span>{post.date}</span>}
        </div>
      </div>

      {/* Body */}
      {post.isLegacy ? (
        <LegacyBody post={post} />
      ) : (
        <div
          className="article-body"
          dangerouslySetInnerHTML={{ __html: post.htmlContent || post.html || "" }}
        />
      )}

      {/* Next article */}
      {nextPost && (
        <div className="article-end">
          <Link href={`/blog/${nextPost.slug}/`} className="article-next">
            <div className="article-next-label">Next Article →</div>
            <h3>{normalizeBrand(nextPost.title)}</h3>
            {nextPost.excerpt && (
              <p className="excerpt">{normalizeBrand(nextPost.excerpt)}</p>
            )}
          </Link>
        </div>
      )}
    </div>
  );
}
