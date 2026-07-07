// publish-blog-post.mjs — Insert a blog post into the cozmio PostgreSQL database
// Usage: node publish-blog-post.mjs
// Reads post content from stdin or a file, inserts into posts table

import postgres from "postgres";
import { readFileSync } from "fs";

const DATABASE_URL = process.env.DATABASE_URL || "postgresql://cozmio:password@localhost:5432/cozmio_db";

const postData = {
  slug: "ai-shouldnt-relearn-you-every-time",
  title: "AI不该每次都重新认识你——主动型智能体的产品判断",
  summary: "2026年，AI Agent已成为科技行业最拥挤的赛道。但绝大多数Agent仍然是被动式的——它们等你开口，而不是主动理解你的场景。本文从技术架构、产品哲学和商业模式三层维度，诊断被动式AI的结构性困境，提出主动型智能体的判断框架，并以Cozmio为案例，解析感知-判断-执行闭环与三层记忆飞轮的核心逻辑。",
  content: readFileSync(new URL("../全新知识库/自媒体/03-发布/AI不该每次都重新认识你——主动型智能体的产品判断.md", import.meta.url).pathname.replace(/^\/([A-Za-z]):/, "$1:"), "utf-8"),
  category: "产品洞察",
  tags: JSON.stringify(["AI Agent", "主动型智能体", "Cozmio", "产品设计", "桌面AI", "记忆系统"]),
  status: "published",
};

async function main() {
  console.log("Connecting to database...");
  const sql = postgres(DATABASE_URL);

  try {
    // Check if post with this slug already exists
    const existing = await sql`SELECT id, slug FROM posts WHERE slug = ${postData.slug} LIMIT 1`;

    if (existing.length > 0) {
      // Update existing post
      console.log(`Post with slug "${postData.slug}" exists (id=${existing[0].id}), updating...`);
      const [updated] = await sql`
        UPDATE posts SET
          title = ${postData.title},
          summary = ${postData.summary},
          content = ${postData.content},
          category = ${postData.category},
          tags = ${postData.tags}::jsonb,
          status = ${postData.status},
          published_at = ${postData.status === "published" ? new Date() : null},
          updated_at = NOW()
        WHERE slug = ${postData.slug}
        RETURNING id, slug, title, status, published_at
      `;
      console.log("✅ Post UPDATED:", JSON.stringify(updated, null, 2));
    } else {
      // Insert new post
      const [inserted] = await sql`
        INSERT INTO posts (slug, title, summary, content, category, tags, status, published_at)
        VALUES (
          ${postData.slug},
          ${postData.title},
          ${postData.summary},
          ${postData.content},
          ${postData.category},
          ${postData.tags}::jsonb,
          ${postData.status},
          ${postData.status === "published" ? new Date() : null}
        )
        RETURNING id, slug, title, status, published_at
      `;
      console.log("✅ Post INSERTED:", JSON.stringify(inserted, null, 2));
    }

    // Verify
    const [verify] = await sql`SELECT slug, title, status, published_at FROM posts WHERE slug = ${postData.slug} LIMIT 1`;
    console.log("\n🔍 Verification:", JSON.stringify(verify, null, 2));

  } catch (err) {
    console.error("❌ Failed:", err);
    process.exit(1);
  } finally {
    await sql.end();
  }
}

main();
