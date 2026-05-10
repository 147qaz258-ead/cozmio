import Link from "next/link";
import type { BlogPostMeta } from "@/lib/blog";

const oldBrandName = ["Pulse", "claw"].join("");
const normalizeBrand = (text: string) => text.split(oldBrandName).join("Cozmio");

interface BlogFeedProps {
  posts: BlogPostMeta[];
}

export function BlogFeed({ posts }: BlogFeedProps) {
  const featured = posts[0];
  const rest = posts.slice(1);

  return (
    <div className="blogv2-feed-main">
      <div className="blogv2-feed-header">
        <h1>思考 Agent 网络怎样从真实工作里长出来</h1>
        <p>产品思考、Agent 设计、桌面节点实践与交付记录</p>
      </div>

      {featured && (
        <Link href={`/blog/${featured.slug}/`} className="blogv2-featured">
          <div className="blogv2-featured-image" aria-hidden="true" />
          <div className="blogv2-featured-meta">
            <span className="blogv2-meta-category">{featured.category}</span>
            <span className="blogv2-meta-dot">&middot;</span>
            <span>{featured.date}</span>
            <span className="blogv2-meta-dot">&middot;</span>
            <span>{featured.readingTime}</span>
          </div>
          <h2>{normalizeBrand(featured.title)}</h2>
          <p className="blogv2-featured-excerpt">
            {normalizeBrand(featured.summary ?? featured.excerpt)}
          </p>
        </Link>
      )}

      <div className="blogv2-feed-divider" />
      <div className="blogv2-feed-list-header">All Posts</div>

      {rest.map((post, index) => (
        <Link
          key={post.slug}
          href={`/blog/${post.slug}/`}
          className="blogv2-feed-item"
        >
          <div className="blogv2-feed-item-number">
            {String(index + 2).padStart(2, "0")}
          </div>
          <div className="blogv2-feed-item-content">
            <div className="blogv2-feed-item-meta">
              <span className="blogv2-meta-category">{post.category}</span>
              <span className="blogv2-meta-dot">&middot;</span>
              <span>{post.date}</span>
              <span className="blogv2-meta-dot">&middot;</span>
              <span>{post.readingTime}</span>
            </div>
            <h3>{normalizeBrand(post.title)}</h3>
            <p className="blogv2-feed-item-excerpt">
              {normalizeBrand(post.summary ?? post.excerpt)}
            </p>
          </div>
        </Link>
      ))}
    </div>
  );
}
