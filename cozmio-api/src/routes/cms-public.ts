import { FastifyInstance } from "fastify";
import { eq, desc, asc } from "drizzle-orm";
import { db } from "../db/index.js";
import { volumes, articles } from "../db/schema.js";
import { ok } from "../lib/response.js";

/**
 * Public CMS routes — no authentication required.
 * These serve published content to the frontend blog pages.
 */
export async function publicCmsRoutes(app: FastifyInstance) {

  // GET /api/cms/volumes — List all published volumes
  app.get("/volumes", async () => {
    const rows = await db.select().from(volumes)
      .where(eq(volumes.status, "published"))
      .orderBy(asc(volumes.volNumber));
    return ok(rows);
  });

  // GET /api/cms/volumes/:volNumber — Get a single volume by its number, with all articles
  app.get("/volumes/:volNumber", async (request: any) => {
    const { volNumber } = request.params as { volNumber: string };

    const [vol] = await db.select().from(volumes)
      .where(eq(volumes.volNumber, volNumber))
      .limit(1);

    if (!vol) {
      return { ok: false, error: { code: "NOT_FOUND", message: "Volume not found" } };
    }

    const artRows = await db.select().from(articles)
      .where(eq(articles.volId, vol.id))
      .orderBy(asc(articles.order));

    return ok({ ...vol, articles: artRows });
  });

  // GET /api/cms/articles/:slug — Get a single article by slug
  app.get("/articles/:slug", async (request: any) => {
    const { slug } = request.params as { slug: string };

    const [article] = await db.select().from(articles)
      .where(eq(articles.slug, slug))
      .limit(1);

    if (!article) {
      return { ok: false, error: { code: "NOT_FOUND", message: "Article not found" } };
    }

    // Also fetch the parent volume info
    const [vol] = await db.select().from(volumes)
      .where(eq(volumes.id, article.volId))
      .limit(1);

    return ok({ ...article, volume: vol });
  });
}
