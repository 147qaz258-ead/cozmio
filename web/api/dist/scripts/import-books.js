import fs from "fs/promises";
import path from "path";
import { fileURLToPath } from "url";
import { db } from "../db/index.js";
import { volumes, articles } from "../db/schema.js";
const __dirname = path.dirname(fileURLToPath(import.meta.url));
const CONTENT_ROOT = path.resolve(__dirname, "../../../web/content/book");
async function importBooks() {
    console.log("Starting book import...");
    const volDirs = (await fs.readdir(CONTENT_ROOT)).filter(d => d.startsWith("vol"));
    for (const volDir of volDirs) {
        const volNumber = volDir.replace("vol", "");
        const volPath = path.join(CONTENT_ROOT, volDir);
        console.log(`Processing Volume ${volNumber}...`);
        // Create volume record
        const [vol] = await db.insert(volumes).values({
            volNumber,
            title: `Cozmio Volume ${volNumber}`,
            description: `Automatically imported content from ${volDir}`,
            status: "published",
        }).returning();
        const files = (await fs.readdir(volPath)).filter(f => f.endsWith(".md")).sort();
        for (let i = 0; i < files.length; i++) {
            const file = files[i];
            const filePath = path.join(volPath, file);
            const content = await fs.readFile(filePath, "utf-8");
            // Extract title from first line
            const lines = content.split("\n");
            const titleLine = lines.find(l => l.startsWith("# ")) || `# Chapter ${i + 1}`;
            const title = titleLine.replace("# ", "").trim();
            const slug = `${volDir}-${file.replace(".md", "")}`;
            console.log(`  Importing Article: ${title} (${slug})...`);
            await db.insert(articles).values({
                volId: vol.id,
                order: String(i + 1),
                title,
                slug,
                content,
                status: "published", // Article schema didn't have status, but content is fine
            }); // Type cast due to minor schema diff if any
        }
    }
    console.log("Import complete!");
    process.exit(0);
}
importBooks().catch(err => {
    console.error("Import failed:", err);
    process.exit(1);
});
//# sourceMappingURL=import-books.js.map