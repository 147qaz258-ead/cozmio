#!/usr/bin/env node
import { spawnSync } from "node:child_process";

const args = new Set(process.argv.slice(2));
const dryRun = args.has("--dry-run");
const confirmed = args.has("--confirm-deploy");

const config = {
  host: process.env.COZMIO_DEPLOY_HOST || "47.76.116.209",
  user: process.env.COZMIO_DEPLOY_USER || "root",
  branch: process.env.COZMIO_DEPLOY_BRANCH || "master",
  webDir: process.env.COZMIO_WEB_DIR || "/root/cozmio-web",
  apiDir: process.env.COZMIO_API_DIR || "/root/cozmio-api",
  webRoot: process.env.COZMIO_WEB_ROOT || "/var/www/cozmio",
  apiPort: process.env.COZMIO_API_PORT || "3001",
  sshKey: process.env.COZMIO_SSH_KEY || "",
};

const remoteScript = [
  "set -euo pipefail",
  "",
  'echo "Deploying to the origin server over SSH. Cloudflare Pages is not used."',
  "",
  `WEB_DIR=${shellQuote(config.webDir)}`,
  `API_DIR=${shellQuote(config.apiDir)}`,
  `WEB_ROOT=${shellQuote(config.webRoot)}`,
  `BRANCH=${shellQuote(config.branch)}`,
  `API_PORT=${shellQuote(config.apiPort)}`,
  "",
  "# Deploy Web (Next.js static export served by nginx)",
  'cd "$WEB_DIR"',
  'git pull --ff-only origin "$BRANCH"',
  "npm install -g pnpm 2>/dev/null || true",
  "pnpm install --frozen-lockfile",
  "NEXT_PUBLIC_API_BASE_URL=/api pnpm run build",
  "test -d out",
  'mkdir -p "$WEB_ROOT"',
  "if ! command -v rsync >/dev/null 2>&1; then",
  '  echo "rsync is required on the server to publish the static frontend safely." >&2',
  "  exit 1",
  "fi",
  'rsync -a --delete out/ "$WEB_ROOT"/',
  "",
  "# Deploy API (Fastify on PM2; nginx proxies /health and /api/)",
  'cd "$API_DIR"',
  'git pull --ff-only origin "$BRANCH"',
  "npm ci",
  "npm run build",
  'PORT="$API_PORT" pm2 restart cozmio-api --update-env || PORT="$API_PORT" pm2 start npm --name cozmio-api -- start',
  "",
  "pm2 save",
  "",
].join("\n");

const sshTarget = `${config.user}@${config.host}`;
const sshArgs = [];
if (config.sshKey) {
  sshArgs.push("-i", config.sshKey);
}
sshArgs.push(sshTarget, "bash -s");

if (dryRun || !confirmed) {
  console.log("Cozmio server deployment helper");
  console.log("Path: SSH/nginx/PM2 origin server, not Cloudflare Pages.");
  console.log(`Target: ${sshTarget}`);
  console.log("");
  console.log("Remote script:");
  console.log(remoteScript);
  if (!dryRun) {
    console.log("");
    console.log("Refusing to deploy without --confirm-deploy.");
    console.log("Run via package script: npm run deploy:server");
    console.log("Or directly: node scripts/deploy-server.mjs --confirm-deploy");
    process.exitCode = 2;
  }
  process.exit();
}

const result = spawnSync("ssh", sshArgs, {
  input: remoteScript,
  stdio: ["pipe", "inherit", "inherit"],
  shell: false,
});

if (result.error) {
  console.error(`Failed to start ssh: ${result.error.message}`);
  process.exit(1);
}

process.exit(result.status ?? 1);

function shellQuote(value) {
  return `'${String(value).replaceAll("'", "'\\''")}'`;
}
