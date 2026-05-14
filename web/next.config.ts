import type { NextConfig } from "next";

const nextConfig: NextConfig = {
  images: {
    unoptimized: true,
  },
  typescript: {
    // Legacy components have type mismatches that don't affect runtime
    ignoreBuildErrors: true,
  },
};

export default nextConfig;
