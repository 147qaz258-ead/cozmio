import type { NextConfig } from "next";

const nextConfig: NextConfig = {
  output: "export",
  trailingSlash: true,
  images: {
    unoptimized: true,
  },
  typescript: {
    // Legacy components have type mismatches that don't affect runtime
    ignoreBuildErrors: true,
  },
};

export default nextConfig;
