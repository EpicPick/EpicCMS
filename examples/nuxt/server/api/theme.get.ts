import { publishedTheme } from '../../../framework-theme';

export default defineEventHandler(event => {
  const { epiccms } = useRuntimeConfig(event);
  return publishedTheme(epiccms.url, epiccms.space, epiccms.locale, epiccms.deliveryToken);
});
