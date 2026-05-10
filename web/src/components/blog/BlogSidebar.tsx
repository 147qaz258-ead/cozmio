import Link from "next/link";
import type { BlogPostMeta } from "@/lib/blog";

interface CategoryCount {
  name: string;
  count: number;
}

interface BlogSidebarProps {
  posts: BlogPostMeta[];
  activeCategory?: string;
}

function computeCategories(posts: BlogPostMeta[]): CategoryCount[] {
  const counts = new Map<string, number>();
  for (const post of posts) {
    const cat = post.category || "Uncategorized";
    counts.set(cat, (counts.get(cat) ?? 0) + 1);
  }
  return Array.from(counts.entries())
    .map(([name, count]) => ({ name, count }))
    .sort((a, b) => b.count - a.count);
}

export function BlogSidebar({ posts, activeCategory }: BlogSidebarProps) {
  const categories = computeCategories(posts);

  return (
    <aside className="blogv2-sidebar">
      <div className="blogv2-sidebar-logo">
        <Link href="/blog">Cozmio Blog</Link>
      </div>

      <div className="blogv2-sidebar-section">
        <div className="blogv2-sidebar-title">Categories</div>
        <Link
          href="/blog"
          className={`blogv2-sidebar-link${!activeCategory ? " active" : ""}`}
        >
          <span>All Posts</span>
          <span className="blogv2-sidebar-count">{posts.length}</span>
        </Link>
        {categories.map((cat) => (
          <Link
            key={cat.name}
            href={`/blog?category=${encodeURIComponent(cat.name)}`}
            className={`blogv2-sidebar-link${activeCategory === cat.name ? " active" : ""}`}
          >
            <span>{cat.name}</span>
            <span className="blogv2-sidebar-count">{cat.count}</span>
          </Link>
        ))}
      </div>

      <div className="blogv2-sidebar-section">
        <div className="blogv2-sidebar-title">Series</div>
        <Link
          href="/blog"
          className="blogv2-sidebar-link"
        >
          <span>OpenClaw 系列</span>
          <span className="blogv2-sidebar-count">
            {posts.filter((p) => p.volume != null).length}
          </span>
        </Link>
      </div>

      <div className="blogv2-sidebar-footer">
        <Link href="/">返回官网</Link>
      </div>
    </aside>
  );
}
