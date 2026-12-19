// Copy into the consuming site. Takes Delivery/Preview `data`, never a Management response.
export function toStory(page, { mapping = {}, fields = {} } = {}) {
  const { assets = {}, contents = {} } = page.references ?? {};
  const names = new Map();
  for (const [source, target] of Object.entries(mapping)) {
    if (names.has(target)) throw new Error(`Ambiguous component: ${target}`);
    names.set(target, source);
  }
  const path = id => contents[id]?.path ?? '';
  const slug = url => url.replace(/^\/+/, '');

  function rich(node) {
    const children = (node.content ?? []).flatMap(rich);
    switch (node.type) {
      case 'text':
        return { type: 'text', text: node.text, marks: (node.marks ?? []).map(type => ({ type })) };
      case 'link': {
        const attrs = node.contentId
          ? { linktype: 'story', uuid: node.contentId, href: path(node.contentId) }
          : { linktype: 'url', href: node.href };
        if (!attrs.href) return children;
        return children.map(child => ({ ...child, marks: [...(child.marks ?? []), { type: 'link', attrs }] }));
      }
      case 'heading':
        return { type: 'heading', attrs: { level: node.level }, content: children };
      case 'quote':
      case 'list_item':
        return { type: node.type === 'quote' ? 'blockquote' : 'list_item',
          content: [{ type: 'paragraph', content: children }] };
      case 'hard_break':
        return { type: 'hard_break' };
      default:
        return { type: node.type, content: children };
    }
  }

  function convert(value) {
    if (Array.isArray(value)) return value.map(convert);
    if (!value || typeof value !== 'object') return value;
    if (value.component && value.fields) return block(value.component, value.id, value.fields);
    if (value.type === 'doc' && Array.isArray(value.content)) return rich(value);
    if (value.assetId) {
      const file = assets[value.assetId];
      return file ? { fieldtype: 'asset', id: file.id, filename: file.url,
        alt: value.alt ?? file.alt ?? '', copyright: file.attribution ?? '' } : null;
    }
    if (value.kind === 'content' || value.kind === 'url') {
      const internal = value.kind === 'content';
      const url = internal ? path(value.contentId) : value.url;
      if (!url) return null;
      return { fieldtype: 'multilink', linktype: internal ? 'story' : 'url',
        id: internal ? value.contentId : '', url: internal ? '' : url,
        cached_url: internal ? slug(url) : url, anchor: value.anchor ?? '',
        target: value.newTab ? '_blank' : '_self' };
    }
    if (value.contentId) return value.contentId;
    return Object.fromEntries(Object.entries(value).map(([k, v]) => [k, convert(v)]));
  }

  function block(key, id, values) {
    const component = names.get(key) ?? key;
    const rename = Object.hasOwn(fields, key) ? fields[key] : {};
    const result = Object.fromEntries(Object.entries(values).map(([k, v]) =>
      [Object.hasOwn(rename, k) ? rename[k] : k, convert(v)]));
    return { ...result, component, _uid: id };
  }

  return { uuid: page.id, name: page.name, lang: page.locale,
    full_slug: slug(page.path), slug: page.path.split('/').at(-1),
    content: block(page.type, page.id, page.content) };
}

export function editable(blok) {
  return { 'data-epic-block-id': blok._uid };
}
