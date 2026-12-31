import type { NextConfig } from "next";
const config: NextConfig = {
  output: "standalone",
  // The media/API routes make the App Router handle unmatched URLs as well.
  experimental: { globalNotFound: true },
};
export default config;
