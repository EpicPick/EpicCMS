import { themeClasses, themeVariables } from './demo-site/theme.js';

/** Only published globals can style a page, including in the editor iframe. */
export async function publishedTheme(cms: string, space: string, locale: string, token: string) {
  if (!token) return null;
  const query = new URLSearchParams({ slug: '/globals/theme', locale });
  const res = await fetch(`${cms}/delivery/v1/${encodeURIComponent(space)}/content?${query}`, {
    headers: { Authorization: `Bearer ${token}` }, redirect: 'error', cache: 'no-store',
  });
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`EpicCMS theme: HTTP ${res.status}`);
  const { data } = await res.json();
  if (data?.type !== 'site_theme' || !data.content) return null;
  return { classes: themeClasses(data.content).join(' '), style: themeVariables(data.content) };
}
