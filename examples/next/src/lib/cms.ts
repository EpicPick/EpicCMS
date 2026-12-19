import type { EpicContentTypes } from '../epiccms';
import type { PageData } from '../components/blocks';

/** Server-side configuration. The delivery token never reaches the browser. */
export function config() {
  const cms = new URL(process.env.EPICCMS_URL ?? 'http://localhost:8080').origin;
  const space = process.env.EPICCMS_SPACE ?? 'atelier';
  const token = process.env.EPICCMS_DELIVERY_TOKEN;
  if (!token) throw new Error('EPICCMS_DELIVERY_TOKEN is missing (see .env.example)');
  return { cms, space, token, locale: process.env.EPICCMS_LOCALE ?? 'fr-FR' };
}

/** Published page by path, or null when it does not exist or is not published. */
export async function page(path: string): Promise<PageData<EpicContentTypes['page']> | null> {
  const { cms, space, token, locale } = config();
  const query = new URLSearchParams({ slug: path, locale, resolve: '1' });
  const res = await fetch(`${cms}/delivery/v1/${encodeURIComponent(space)}/content?${query}`, {
    headers: { Authorization: `Bearer ${token}` },
    next: { revalidate: 30 },
  });
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`Delivery API: HTTP ${res.status}`);
  const { data } = await res.json();
  return data.type === 'page' ? data : null;
}
