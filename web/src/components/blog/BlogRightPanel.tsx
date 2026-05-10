import Link from "next/link";
import type { BlogPostMeta } from "@/lib/blog";

interface BlogRightPanelProps {
  posts: BlogPostMeta[];
}

function computeTagCloud(posts: BlogPostMeta[]): { tag: string; count: number }[] {
  const counts = new Map<string, number>();
  for (const post of posts) {
    for (const tag of post.tags) {
      counts.set(tag, (counts.get(tag) ?? 0) + 1);
    }
  }
  return Array.from(counts.entries())
    .map(([tag, count]) => ({ tag, count }))
    .sort((a, b) => b.count - a.count);
}

function tagSize(count: number, max: number): string {
  if (count >= max * 0.8) return "blogv2-tag-lg";
  if (count >= max * 0.4) return "blogv2-tag-md";
  return "blogv2-tag-sm";
}

export function BlogRightPanel({ posts }: BlogRightPanelProps) {
  const tagCloud = computeTagCloud(posts);
  const maxCount = tagCloud.length > 0 ? tagCloud[0].count : 1;
  const recentPosts = posts.slice(0, 5);

  return (
    <aside className="blogv2-right">
      <div className="blogv2-right-section">
        <div className="blogv2-right-title">Tags</div>
        <div className="blogv2-tag-cloud">
          {tagCloud.map((t) => (
            <span key={t.tag} className={`blogv2-tag ${tagSize(t.count, maxCount)}`}>
              {t.tag}
            </span>
          ))}
        </div>
      </div>

      <div className="blogv2-right-section">
        <div className="blogv2-right-title">Recent</div>
        {recentPosts.map((post) => (
          <Link
            key={post.slug}
            href={`/blog/${post.slug}/`}
            className="blogv2-recent-item"
          >
            <h4>{post.title}</h4>
            <span className="blogv2-recent-date">{post.date}</span>
          </Link>
        ))}
      </div>

      <div className="blogv2-right-section">
        <div className="blogv2-about-card">
          <h4>About</h4>
          <p>
            Cozmio 的公开记录，关于 Agent 网络、桌面节点和真实交付。
          </p>
        </div>
      </div>
    </aside>
  );
}
