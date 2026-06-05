import { eq, asc, desc, and } from "drizzle-orm";
import { db } from "../db/index.js";
import { volumes, articles, posts } from "../db/schema.js";
import { ok } from "../lib/response.js";
import fs from "fs/promises";
import path from "path";
// Resolve content root: try multiple strategies
const CONTENT_ROOT = (() => {
    // Strategy 1: relative to cozmio-api working directory
    const fromCwd = path.resolve(process.cwd(), "../content/book");
    // Strategy 2: hardcoded fallback for this specific project
    const hardcoded = "D:/C_Projects/Agent/cozmio/web/content/book";
    return fromCwd.includes("content") ? fromCwd : hardcoded;
})();
/**
 * Reads volumes and articles directly from the filesystem.
 * This is the fallback when the database is not available.
 */
async function readVolumesFromDisk() {
    try {
        const entries = await fs.readdir(CONTENT_ROOT);
        const volDirs = entries.filter(d => d.startsWith("vol")).sort();
        const result = [];
        for (const volDir of volDirs) {
            const volNumber = volDir.replace("vol", "");
            const volPath = path.join(CONTENT_ROOT, volDir);
            const files = (await fs.readdir(volPath)).filter(f => f.endsWith(".md")).sort();
            const articleList = [];
            for (let i = 0; i < files.length; i++) {
                const file = files[i];
                const content = await fs.readFile(path.join(volPath, file), "utf-8");
                const lines = content.split("\n");
                const titleLine = lines.find(l => l.startsWith("# ")) || `# Chapter ${i + 1}`;
                const title = titleLine.replace("# ", "").trim();
                articleList.push({
                    id: `${volDir}-${i}`,
                    title,
                    slug: `${volDir}-${file.replace(".md", "")}`,
                    content,
                    order: String(i + 1),
                });
            }
            result.push({
                id: `fs-${volDir}`,
                volNumber,
                title: articleList[0]?.title || `Volume ${volNumber}`,
                description: `${articleList.length} 个章节`,
                status: "published",
                createdAt: new Date().toISOString(),
                updatedAt: new Date().toISOString(),
                articles: articleList,
            });
        }
        return result;
    }
    catch (err) {
        console.error("Failed to read from disk:", err);
        return [];
    }
}
/**
 * Public CMS routes — no authentication required.
 * Tries database first, falls back to filesystem.
 */
export async function publicCmsRoutes(app) {
    // GET /api/cms/volumes — List all published volumes
    app.get("/volumes", async () => {
        try {
            const rows = await db.select().from(volumes)
                .where(eq(volumes.status, "published"))
                .orderBy(asc(volumes.volNumber));
            if (rows.length > 0)
                return ok(rows);
        }
        catch (err) {
            console.log("DB unavailable, falling back to filesystem:", err.message);
        }
        // Fallback: read from disk
        const fsVolumes = await readVolumesFromDisk();
        // Strip articles from listing
        return ok(fsVolumes.map(({ articles, ...v }) => v));
    });
    // GET /api/cms/volumes/:volNumber — Get a single volume with articles
    app.get("/volumes/:volNumber", async (request) => {
        const { volNumber } = request.params;
        // Try database first
        try {
            const [vol] = await db.select().from(volumes)
                .where(eq(volumes.volNumber, volNumber))
                .limit(1);
            if (vol) {
                const artRows = await db.select().from(articles)
                    .where(eq(articles.volId, vol.id))
                    .orderBy(asc(articles.order));
                return ok({ ...vol, articles: artRows });
            }
        }
        catch (err) {
            console.log("DB unavailable for volume detail, falling back:", err.message);
        }
        // Fallback: filesystem
        const fsVolumes = await readVolumesFromDisk();
        const vol = fsVolumes.find(v => v.volNumber === volNumber);
        if (!vol) {
            return { ok: false, error: { code: "NOT_FOUND", message: "Volume not found" } };
        }
        return ok(vol);
    });
    // GET /api/cms/posts — List all published independent blog posts
    app.get("/posts", async (request) => {
        const { category } = request.query;
        try {
            const conditions = [eq(posts.status, "published")];
            if (category && category !== "all") {
                conditions.push(eq(posts.category, category));
            }
            const rows = await db.select().from(posts)
                .where(and(...conditions))
                .orderBy(desc(posts.publishedAt));
            return ok(rows);
        }
        catch (err) {
            request.log.error("DB failed to fetch posts:", err);
            return { ok: false, error: { code: "DB_ERROR", message: err.message } };
        }
    });
    // GET /api/cms/posts/:slug — Get a single blog post by slug
    app.get("/posts/:slug", async (request) => {
        const { slug } = request.params;
        try {
            const [post] = await db.select().from(posts)
                .where(eq(posts.slug, slug))
                .limit(1);
            if (!post) {
                return { ok: false, error: { code: "NOT_FOUND", message: "Article not found" } };
            }
            return ok(post);
        }
        catch (err) {
            request.log.error("DB failed to fetch post:", err);
            return { ok: false, error: { code: "DB_ERROR", message: err.message } };
        }
    });
}
//# sourceMappingURL=cms-public.js.map