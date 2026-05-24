import { and, eq } from "drizzle-orm";
import { createHash } from "crypto";
import { db } from "../db/index.js";
import { downloadVersions } from "../db/schema.js";
import { S3Client, GetObjectCommand } from "@aws-sdk/client-s3";
import { getSignedUrl } from "@aws-sdk/s3-request-presigner";
const s3 = new S3Client({
    region: "auto",
    endpoint: `https://${process.env.R2_ACCOUNT_ID}.r2.cloudflarestorage.com`,
    credentials: {
        accessKeyId: process.env.R2_ACCESS_KEY_ID,
        secretAccessKey: process.env.R2_SECRET_ACCESS_KEY,
    },
});
function compareVersions(current, latest) {
    const parse = (value) => value
        .split("-")[0]
        .split(".")
        .map((part) => Number.parseInt(part, 10) || 0);
    const left = parse(current);
    const right = parse(latest);
    const length = Math.max(left.length, right.length);
    for (let index = 0; index < length; index += 1) {
        const diff = (left[index] ?? 0) - (right[index] ?? 0);
        if (diff !== 0)
            return diff;
    }
    return 0;
}
async function computeSignature(fileKey) {
    const object = await s3.send(new GetObjectCommand({
        Bucket: process.env.R2_BUCKET,
        Key: fileKey,
    }));
    const body = object.Body;
    if (!body?.transformToByteArray) {
        throw new Error("Unable to read update package body");
    }
    const bytes = await body.transformToByteArray();
    return `sha256:${createHash("sha256").update(Buffer.from(bytes)).digest("hex")}`;
}
export async function publicUpdatesRoutes(app) {
    app.get("/updates/check", async (request) => {
        const { version: currentVersion = "0.0.0" } = request.query;
        const [latest] = await db
            .select()
            .from(downloadVersions)
            .where(and(eq(downloadVersions.platform, "windows"), eq(downloadVersions.isActive, true), eq(downloadVersions.isLatest, true)))
            .limit(1);
        if (!latest) {
            return {
                needs_update: false,
                latest_version: currentVersion,
                channel: "stable",
                notes: "",
                download_url: "",
                signature: "",
            };
        }
        const signedUrl = await getSignedUrl(s3, new GetObjectCommand({
            Bucket: process.env.R2_BUCKET,
            Key: latest.fileKey,
        }), { expiresIn: 900 });
        const signature = await computeSignature(latest.fileKey);
        const needsUpdate = compareVersions(currentVersion, latest.version) < 0;
        return {
            needs_update: needsUpdate,
            latest_version: latest.version,
            channel: latest.accessLevel,
            notes: latest.changelog ?? "",
            download_url: signedUrl,
            signature,
        };
    });
}
//# sourceMappingURL=updates.js.map