import type { EpicContentTypes, EpicNestedBlock } from '../epiccms';
import { EPIC_SCHEMA_VERSIONS } from '../epiccms';

export interface Refs {
  assets?: Record<string, { url: string; alt?: string | null }>;
  contents?: Record<string, { path: string }>;
}
export interface PageData {
  content: EpicContentTypes['page'];
  references?: Refs;
}

/** Blocks rendered by this site; declared to EpicCMS with their schema versions. */
export const SUPPORTED = ['hero', 'text', 'cards', 'card', 'faq', 'faq_item'] as const;
export type Supported = (typeof SUPPORTED)[number];
export const SITE_BLOCKS = { ...Object.fromEntries(SUPPORTED.map((k) => [k, EPIC_SCHEMA_VERSIONS[k]])), site_theme: [1] };

export function isSupported(b: EpicNestedBlock): b is Extract<EpicNestedBlock, { component: Supported }> {
  return (SUPPORTED as readonly string[]).includes(b.component);
}

/** Runtime configuration (read on each request, never bundled for the browser). */
export function config() {
  const cms = new URL(process.env.EPICCMS_URL ?? 'http://localhost:8080').origin;
  return {
    cms,
    space: process.env.EPICCMS_SPACE ?? 'atelier',
    token: process.env.EPICCMS_DELIVERY_TOKEN ?? '',
    locale: process.env.EPICCMS_LOCALE ?? 'fr-FR',
  };
}

export const frameHeaders = (cms: string) => ({
  // The EpicCMS editor embeds the site in an iframe for the preview.
  'Content-Security-Policy': `frame-ancestors 'self' ${cms}`,
  'X-Content-Type-Options': 'nosniff',
});

async function get(url: string, token: string): Promise<PageData | null> {
  const res = await fetch(url, { headers: { Authorization: `Bearer ${token}` } });
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`EpicCMS: HTTP ${res.status}`);
  const { data } = await res.json();
  return data.type === 'page' ? data : null;
}

/** Published page (Delivery API). */
export function published(path: string) {
  const { cms, space, token, locale } = config();
  if (!token) throw new Error('EPICCMS_DELIVERY_TOKEN is missing (see .env.example)');
  const query = new URLSearchParams({ slug: path, locale, resolve: '1' });
  return get(`${cms}/delivery/v1/${encodeURIComponent(space)}/content?${query}`, token);
}

/** Saved draft (Preview API) with the short-lived token handed over by the editor. */
export function draft(contentId: string, locale: string, previewToken: string) {
  const { cms, space } = config();
  const query = new URLSearchParams({ locale });
  return get(`${cms}/preview/v1/${encodeURIComponent(space)}/contents/${encodeURIComponent(contentId)}?${query}`, previewToken);
}

export function href(link: { kind: 'url'; url: string; anchor?: string } | { kind: 'content'; contentId: string; anchor?: string } | undefined, refs: Refs) {
  if (!link) return undefined;
  const target = link.kind === 'url' ? link.url : refs.contents?.[link.contentId]?.path;
  return target && link.anchor ? `${target}#${link.anchor}` : target;
}
