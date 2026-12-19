// Proxies the Delivery API so the token never reaches the browser.
export default defineEventHandler(async (event) => {
  const { epiccms } = useRuntimeConfig(event);
  if (!epiccms.deliveryToken) throw createError({ statusCode: 500, statusMessage: 'NUXT_EPICCMS_DELIVERY_TOKEN is missing' });
  const path = String(getQuery(event).path ?? '/');
  const query = new URLSearchParams({ slug: path, locale: epiccms.locale, resolve: '1' });
  const res = await fetch(`${epiccms.url}/delivery/v1/${encodeURIComponent(epiccms.space)}/content?${query}`, {
    headers: { Authorization: `Bearer ${epiccms.deliveryToken}` },
  });
  if (res.status === 404) throw createError({ statusCode: 404, statusMessage: 'Page introuvable' });
  if (!res.ok) throw createError({ statusCode: 502, statusMessage: `Delivery API: HTTP ${res.status}` });
  const { data } = await res.json();
  if (data.type !== 'page') throw createError({ statusCode: 404, statusMessage: 'Page introuvable' });
  return data;
});
