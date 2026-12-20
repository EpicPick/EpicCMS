import type { NextConfig } from 'next';
import { fileURLToPath } from 'node:url';

const cms = new URL(process.env.EPICCMS_URL ?? 'http://localhost:8080').origin;

const config: NextConfig = {
  turbopack: { root: fileURLToPath(new URL('../', import.meta.url)) },
  poweredByHeader: false,
  async headers() {
    // The EpicCMS editor embeds the site in an iframe for the preview.
    return [{ source: '/:path*', headers: [
      { key: 'Content-Security-Policy', value: `frame-ancestors 'self' ${cms}` },
      { key: 'X-Content-Type-Options', value: 'nosniff' },
    ] }];
  },
};

export default config;
