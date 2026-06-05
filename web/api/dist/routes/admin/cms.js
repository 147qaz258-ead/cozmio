import { eq, desc } from "drizzle-orm";
import { db } from "../../db/index.js";
import { volumes, articles, posts } from "../../db/schema.js";
import { validateSession } from "../../services/session.js";
import { ok, error } from "../../lib/response.js";
export async function cmsRoutes(app) {
    // Admin Auth Middleware
    async function adminMiddleware(request, reply) {
        const token = request.cookies.session_token;
        if (!token) {
            return reply.status(401).send({ ok: false, error: { code: "UNAUTHORIZED", message: "Not authenticated" } });
        }
        const user = await validateSession(token);
        if (!user || user.role !== "admin") {
            return reply.status(403).send({ ok: false, error: { code: "FORBIDDEN", message: "Admin access required" } });
        }
        request.user = user;
    }
    // GET /api/admin/volumes - List all volumes
    app.get("/volumes", { preHandler: [adminMiddleware] }, async () => {
        const rows = await db.select().from(volumes).orderBy(desc(volumes.volNumber));
        return ok(rows);
    });
    // POST /api/admin/volumes - Create volume
    app.post("/volumes", { preHandler: [adminMiddleware] }, async (request) => {
        const { volNumber, title, description, coverImage, status } = request.body;
        if (!volNumber || !title)
            return error("VALIDATION_ERROR", "Volume number and title are required", 400);
        const [row] = await db.insert(volumes).values({
            volNumber,
            title,
            description,
            coverImage,
            status: status || "draft",
        }).returning();
        return ok(row);
    });
    // GET /api/admin/volumes/:id - Get volume with articles
    app.get("/volumes/:id", { preHandler: [adminMiddleware] }, async (request) => {
        const { id } = request.params;
        const [vol] = await db.select().from(volumes).where(eq(volumes.id, id)).limit(1);
        if (!vol)
            return error("NOT_FOUND", "Volume not found", 404);
        const artRows = await db.select().from(articles).where(eq(articles.volId, id)).orderBy(articles.order);
        return ok({ ...vol, articles: artRows });
    });
    // PATCH /api/admin/volumes/:id - Update volume
    app.patch("/volumes/:id", { preHandler: [adminMiddleware] }, async (request) => {
        const { id } = request.params;
        const updateData = request.body;
        const [row] = await db.update(volumes)
            .set({ ...updateData, updatedAt: new Date() })
            .where(eq(volumes.id, id))
            .returning();
        if (!row)
            return error("NOT_FOUND", "Volume not found", 404);
        return ok(row);
    });
    // POST /api/admin/articles - Create article
    app.post("/articles", { preHandler: [adminMiddleware] }, async (request) => {
        const { volId, title, slug, content, order, videoUrl } = request.body;
        if (!volId || !title || !slug || !content) {
            return error("VALIDATION_ERROR", "Required fields missing", 400);
        }
        const [row] = await db.insert(articles).values({
            volId,
            title,
            slug,
            content,
            order: order || "0",
            videoUrl,
        }).returning();
        return ok(row);
    });
    // PATCH /api/admin/articles/:id - Update article
    app.patch("/articles/:id", { preHandler: [adminMiddleware] }, async (request) => {
        const { id } = request.params;
        const updateData = request.body;
        const [row] = await db.update(articles)
            .set({ ...updateData, updatedAt: new Date() })
            .where(eq(articles.id, id))
            .returning();
        if (!row)
            return error("NOT_FOUND", "Article not found", 404);
        return ok(row);
    });
    // DELETE /api/admin/articles/:id - Delete article
    app.delete("/articles/:id", { preHandler: [adminMiddleware] }, async (request) => {
        const { id } = request.params;
        const [row] = await db.delete(articles).where(eq(articles.id, id)).returning();
        if (!row)
            return error("NOT_FOUND", "Article not found", 404);
        return ok({ id: row.id });
    });
    // GET /api/admin/posts - List all posts
    app.get("/posts", { preHandler: [adminMiddleware] }, async () => {
        const rows = await db.select().from(posts).orderBy(desc(posts.createdAt));
        return ok(rows);
    });
    // GET /api/admin/posts/:id - Get single post by id
    app.get("/posts/:id", { preHandler: [adminMiddleware] }, async (request) => {
        const { id } = request.params;
        const [row] = await db.select().from(posts).where(eq(posts.id, id)).limit(1);
        if (!row)
            return error("NOT_FOUND", "Post not found", 404);
        return ok(row);
    });
    // POST /api/admin/posts - Create post
    app.post("/posts", { preHandler: [adminMiddleware] }, async (request) => {
        const { slug, title, summary, content, coverImage, category, tags, status, publishedAt } = request.body;
        if (!slug || !title || !content) {
            return error("VALIDATION_ERROR", "Slug, title, and content are required", 400);
        }
        const [row] = await db.insert(posts).values({
            slug,
            title,
            summary,
            content,
            coverImage,
            category: category || "general",
            tags: tags || [],
            status: status || "draft",
            publishedAt: status === "published" ? (publishedAt ? new Date(publishedAt) : new Date()) : null,
        }).returning();
        return ok(row);
    });
    // PATCH /api/admin/posts/:id - Update post
    app.patch("/posts/:id", { preHandler: [adminMiddleware] }, async (request) => {
        const { id } = request.params;
        const updateData = request.body;
        if (updateData.status === "published" && !updateData.publishedAt) {
            updateData.publishedAt = new Date();
        }
        else if (updateData.status === "draft") {
            updateData.publishedAt = null;
        }
        const [row] = await db.update(posts)
            .set({ ...updateData, updatedAt: new Date() })
            .where(eq(posts.id, id))
            .returning();
        if (!row)
            return error("NOT_FOUND", "Post not found", 404);
        return ok(row);
    });
    // DELETE /api/admin/posts/:id - Delete post
    app.delete("/posts/:id", { preHandler: [adminMiddleware] }, async (request) => {
        const { id } = request.params;
        const [row] = await db.delete(posts).where(eq(posts.id, id)).returning();
        if (!row)
            return error("NOT_FOUND", "Post not found", 404);
        return ok({ id: row.id });
    });
}
//# sourceMappingURL=cms.js.map