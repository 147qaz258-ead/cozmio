import { FastifyInstance } from "fastify";
import { ok, error } from "../lib/response.js";

// GitHub Releases API source. Mechanically returns the newest release's
// matching asset's browser_download_url. No semantic interpretation —
// "latest" comes from GitHub's own "/releases/latest" endpoint.
const GITHUB_OWNER = process.env.GITHUB_RELEASES_OWNER || "147qaz258-ead";
const GITHUB_REPO = process.env.GITHUB_RELEASES_REPO || "cozmio";
const GITHUB_API = `https://api.github.com/repos/${GITHUB_OWNER}/${GITHUB_REPO}/releases/latest`;

// Mechanical asset-name patterns per platform. Anything matching → use it.
// Picks the FIRST matching asset (deterministic by GitHub's asset order).
const ASSET_PATTERNS: Record<string, RegExp> = {
  windows: /_x64-setup\.exe$/i,
  macos: /\.dmg$/i,
  linux: /\.AppImage$|\.deb$/i,
};

interface CachedRelease {
  fetched_at: number;
  tag_name: string;
  assets: Array<{ name: string; browser_download_url: string; size: number }>;
}

let cache: CachedRelease | null = null;
const CACHE_TTL_MS = 60_000;

async function fetchLatestRelease(): Promise<CachedRelease | null> {
  if (cache && Date.now() - cache.fetched_at < CACHE_TTL_MS) {
    return cache;
  }
  try {
    const res = await fetch(GITHUB_API, {
      headers: {
        "User-Agent": "cozmio-web-api",
        Accept: "application/vnd.github+json",
        ...(process.env.GITHUB_TOKEN
          ? { Authorization: `Bearer ${process.env.GITHUB_TOKEN}` }
          : {}),
      },
    });
    if (!res.ok) return cache; // serve stale on transient failure
    const data = (await res.json()) as {
      tag_name: string;
      assets: Array<{ name: string; browser_download_url: string; size: number }>;
    };
    cache = {
      fetched_at: Date.now(),
      tag_name: data.tag_name,
      assets: data.assets || [],
    };
    return cache;
  } catch {
    return cache; // serve stale on network failure
  }
}

export async function publicDownloadsRoutes(app: FastifyInstance) {
  // GET /api/downloads/latest?platform=windows
  // GET /api/downloads/latest?platform=windows&redirect=1
  app.get("/downloads/latest", async (request, reply) => {
    const { platform = "windows", redirect } = request.query as {
      platform?: string;
      redirect?: string | boolean;
    };

    const pattern = ASSET_PATTERNS[platform];
    if (!pattern) {
      return error("UNSUPPORTED_PLATFORM", `Unsupported platform: ${platform}`, 400);
    }

    const release = await fetchLatestRelease();
    if (!release) {
      return error("UPSTREAM_UNAVAILABLE", "GitHub Releases API unreachable", 503);
    }

    const asset = release.assets.find((a) => pattern.test(a.name));
    if (!asset) {
      return error(
        "NOT_FOUND",
        `No matching asset for platform=${platform} in release ${release.tag_name}`,
        404
      );
    }

    const wantRedirect = redirect === "1" || redirect === "true" || redirect === true;
    if (wantRedirect) {
      return reply.redirect(asset.browser_download_url, 302);
    }

    return ok({
      version: release.tag_name,
      platform,
      filename: asset.name,
      size: asset.size,
      downloadUrl: asset.browser_download_url,
    });
  });
}
