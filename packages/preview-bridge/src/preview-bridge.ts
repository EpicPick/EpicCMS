/**
 * EpicCMS Preview Bridge — framework-agnostic, dependency-free ES module.
 *
 * Load it in your site, mark editable blocks with `data-epic-block-id` (and optionally
 * `data-epic-component` / `data-epic-field`), then:
 *
 * ```js
 * import { createBridge } from '/sdk/preview-bridge.js';
 * const bridge = createBridge({
 *   cmsOrigin: 'https://cms.example.com',
 *   incremental: true,
 *   onInit: async (ctx) => render((await ctx.fetchDraft()).data),
 *   onContentUpdated: (doc) => render(doc),
 * });
 * ```
 *
 * Security: messages are accepted only from `cmsOrigin` and from the parent window,
 * with the expected protocol, version, session id and message type. The preview token
 * is kept in memory only and is never written to the URL or to storage.
 */
import {
  EDITOR_TO_SITE,
  PROTOCOL,
  VERSION,
  isEnvelope,
  type ContentUpdatedPayload,
  type Document,
  type EditorInitPayload,
  type Envelope,
  type LockedBlocks,
  type MessageType,
} from './protocol.js';
import { createEditing } from './editing.js';

export * from './protocol.js';

export const BRIDGE_VERSION = '0.3.0';

/** Nested block renderers, each version explicitly supported. `site_theme` may be
 *  listed too: it tells Epic the site applies the `/globals/theme` global. */
export type SiteBlocks = Readonly<Record<string, readonly number[]>>;

export function validateSiteBlocks(value: unknown): asserts value is SiteBlocks {
  if (!value || typeof value !== 'object' || Array.isArray(value) || Object.keys(value).length > 500)
    throw new Error('Invalid siteBlocks object');
  for (const [key, versions] of Object.entries(value)) {
    if (!/^[a-z][a-z0-9_]{0,63}$/.test(key) || !Array.isArray(versions) ||
        versions.length < 1 || versions.length > 64 ||
        versions.some(v => !Number.isInteger(v) || v < 1 || v > 2147483647))
      throw new Error(`Invalid schema versions for ${key}`);
  }
}

/** Build the declaration from the same registry used to render the site. */
export function createEpicCMS<T extends Record<string, unknown>>(options: {
  space: string;
  components: T;
  versions?: Partial<Record<keyof T, readonly number[]>>;
}) {
  const { space, components, versions } = options;
  if (!space.trim()) throw new Error('A space slug is required');
  const siteBlocks: SiteBlocks = Object.fromEntries(Object.keys(components).map(key => {
    if (components[key] == null) throw new Error(`Missing renderer: ${key}`);
    return [key, versions?.[key] ?? [1]];
  }));
  validateSiteBlocks(siteBlocks);
  return {
    space, components, siteBlocks,
    supports(key: string, version: number) {
      return Object.prototype.hasOwnProperty.call(siteBlocks, key) && siteBlocks[key].includes(version);
    },
    preview(bridge: BridgeOptions) {
      return createBridge({ ...bridge, space, siteBlocks });
    },
  };
}

export interface PreviewContext extends EditorInitPayload {
  sessionId: string;
  /** Fetches the saved draft (with resolved references) from the Preview API. */
  fetchDraft(): Promise<any>;
}

export interface BridgeOptions {
  space?: string;
  siteBlocks?: SiteBlocks;
  /** Exact origin of the EpicCMS admin allowed to drive this page. */
  cmsOrigin: string;
  /** true if the site re-renders from `content_updated` snapshots without reloading. */
  incremental?: boolean;
  framework?: string;
  /** Override preview detection (default: `epic_preview` query parameter inside an iframe). */
  sessionId?: string | null;
  onInit?(ctx: PreviewContext): void | Promise<void>;
  onContentUpdated?(document: Document, payload: ContentUpdatedPayload, ctx: PreviewContext): void | Promise<void>;
  onViewportChanged?(viewport: { width: number; height: number; device: string }): void;
  /** Called for links clicked inside the preview; return true to let the bridge ask the editor to navigate. */
  interceptNavigation?: boolean;
}

export interface Bridge {
  readonly sessionId: string;
  readonly context: PreviewContext | null;
  /** Number of incoming messages rejected by the security checks (useful for tests). */
  readonly rejected: number;
  select(blockId: string | null): void;
  /** Re-attach overlays after the site re-rendered outside of `onContentUpdated`. */
  refresh(): void;
  destroy(): void;
}

const OVERLAY_COLOR = '#5b4bff';

function css(el: HTMLElement, styles: Partial<CSSStyleDeclaration>) {
  Object.assign(el.style, styles);
}

function makeOverlay(kind: 'hover' | 'select'): HTMLDivElement {
  const box = document.createElement('div');
  box.setAttribute('data-epic-overlay', kind);
  css(box, {
    position: 'absolute',
    pointerEvents: 'none',
    zIndex: '2147483646',
    border: kind === 'select' ? `2px solid ${OVERLAY_COLOR}` : `1px dashed ${OVERLAY_COLOR}`,
    borderRadius: '6px',
    boxShadow: kind === 'select' ? '0 0 0 4px rgba(91,75,255,.18)' : 'none',
    display: 'none',
    transition: 'all 80ms ease-out',
  });
  if (kind === 'select') {
    const label = document.createElement('span');
    css(label, {
      position: 'absolute',
      top: '-24px',
      left: '-2px',
      background: OVERLAY_COLOR,
      color: '#fff',
      font: '600 11px/1.6 system-ui, sans-serif',
      padding: '1px 8px',
      borderRadius: '5px 5px 5px 0',
      whiteSpace: 'nowrap',
    });
    box.appendChild(label);
  }
  document.body.appendChild(box);
  return box;
}

/** Open shadow roots of `<epic-region>` elements (server-rendered regions, ADR-010). */
function regionRoots(): ParentNode[] {
  return [document, ...Array.from(document.querySelectorAll('epic-region'))
    .map(r => r.shadowRoot).filter((r): r is ShadowRoot => !!r)];
}

function blockElement(id: string | null): HTMLElement | null {
  if (!id) return null;
  const selector = `[data-epic-block-id="${CSS.escape(id)}"]`;
  for (const root of regionRoots()) {
    const el = root.querySelector<HTMLElement>(selector);
    if (el) return el;
  }
  return null;
}

/** The event target inside open shadow roots (events are retargeted to the host). */
function innerTarget(e: Event): EventTarget | null {
  return e.composedPath?.()[0] ?? e.target;
}

function place(box: HTMLDivElement, el: HTMLElement | null, label?: string) {
  if (!el) {
    box.style.display = 'none';
    return;
  }
  const r = el.getBoundingClientRect();
  css(box, {
    display: 'block',
    top: `${r.top + window.scrollY - 4}px`,
    left: `${r.left + window.scrollX - 4}px`,
    width: `${r.width + 8}px`,
    height: `${r.height + 8}px`,
  });
  const span = box.querySelector('span');
  if (span) span.textContent = label ?? '';
}

function uuid(): string {
  return typeof crypto !== 'undefined' && 'randomUUID' in crypto ? crypto.randomUUID() : String(Date.now() + Math.random());
}

/** Returns null when the page is not running inside the EpicCMS editor. */
export function createBridge(options: BridgeOptions): Bridge | null {
  const params = new URLSearchParams(window.location.search);
  const sessionId = options.sessionId ?? params.get('epic_preview');
  if (!sessionId || window.parent === window) return null;
  if (options.siteBlocks !== undefined) validateSiteBlocks(options.siteBlocks);
  const cmsOrigin = new URL(options.cmsOrigin).origin;
  let ctx: PreviewContext | null = null;
  let selected: string | null = null;
  let rejected = 0;
  const hover = makeOverlay('hover');
  const selection = makeOverlay('select');

  let locked: LockedBlocks = {};
  let deferred: ContentUpdatedPayload | null = null;
  const send = (type: MessageType, payload: Record<string, unknown> = {}) => {
    const msg: Envelope = { protocol: PROTOCOL, version: VERSION, sessionId, type, requestId: uuid(), payload };
    window.parent.postMessage(msg, cmsOrigin);
  };

  const editing = createEditing({
    send,
    blockElement,
    findBlock,
    innerTarget,
    selected: () => selected,
    document: () => ctx?.document ?? null,
    locked: () => locked,
    refresh: () => redraw(),
    onFinished: () => {
      const p = deferred;
      deferred = null;
      if (p) void update(p).catch(fail);
    },
  });

  const labelOf = (el: HTMLElement | null) => el?.getAttribute('data-epic-component') ?? el?.getAttribute('data-epic-label') ?? 'Bloc';
  const redraw = () => {
    const el = blockElement(selected);
    const name = selected ? locked[selected] : undefined;
    const label = name ? `⟳ ${name}` : labelOf(el);
    place(selection, el, label);
    // the toolbar already names the block
    selection.querySelector('span')!.style.display = editing.enabled ? 'none' : '';
    editing.redraw(el, label);
  };
  const select = (id: string | null, scroll = false) => {
    selected = id;
    const el = blockElement(id);
    if (scroll && el) el.scrollIntoView({ block: 'center', behavior: 'smooth' });
    redraw();
    window.setTimeout(redraw, 350);
  };

  const fail = (err: unknown) => send('render_error', { message: err instanceof Error ? err.message : String(err), type: 'content_updated' });

  const update = async (p: ContentUpdatedPayload) => {
    if (!ctx) return;
    ctx.document = p.document;
    ctx.revision = p.revision;
    locked = p.locked ?? {};
    // redrawing the page would move the caret: wait for the end of the text edit
    if (editing.writing) {
      deferred = { ...p, saved: p.saved || !!deferred?.saved };
      return;
    }
    if (options.onContentUpdated) {
      await options.onContentUpdated(p.document, p, ctx);
    } else if (p.saved) {
      sessionStorage.setItem('epic_preview_scroll', String(window.scrollY));
      window.location.reload();
      return;
    }
    redraw();
    send('render_complete', { revision: p.revision, saved: p.saved });
  };

  const onMessage = async (event: MessageEvent) => {
    if (event.origin !== cmsOrigin || event.source !== window.parent || !isEnvelope(event.data) || event.data.sessionId !== sessionId || !EDITOR_TO_SITE.has(event.data.type)) {
      if (isEnvelope(event.data) || event.origin !== window.location.origin) rejected++;
      return;
    }
    const msg = event.data as Envelope<any>;
    try {
      switch (msg.type) {
        case 'editor_init': {
          const p = msg.payload as EditorInitPayload;
          if (options.space && p.space !== options.space) throw new Error('Unexpected EpicCMS space');
          if (typeof p.token !== 'string' || typeof p.contentId !== 'string') throw new Error('invalid editor_init payload');
          ctx = {
            ...p,
            sessionId,
            fetchDraft: async () => {
              const url = `${p.apiBase.replace(/\/$/, '')}/preview/v1/${encodeURIComponent(p.space)}/contents/${encodeURIComponent(p.contentId)}?locale=${encodeURIComponent(p.locale)}`;
              const res = await fetch(url, { headers: { Authorization: `Bearer ${p.token}` }, credentials: 'omit', cache: 'no-store' });
              if (!res.ok) throw new Error(`preview API returned ${res.status}`);
              return res.json();
            },
          };
          locked = p.locked ?? {};
          editing.enable(p.editing ?? null);
          await options.onInit?.(ctx);
          select(p.selectedBlockId ?? null);
          send('render_complete', { revision: p.revision, phase: 'init' });
          break;
        }
        case 'select_block':
          select(typeof msg.payload.blockId === 'string' ? msg.payload.blockId : null, true);
          break;
        case 'scroll_to_block':
          select(typeof msg.payload.blockId === 'string' ? msg.payload.blockId : selected, true);
          break;
        case 'highlight_block': {
          const el = blockElement(typeof msg.payload.blockId === 'string' ? msg.payload.blockId : null);
          place(hover, el);
          break;
        }
        case 'content_updated': {
          const p = msg.payload as ContentUpdatedPayload;
          if (!p.document || typeof p.revision !== 'number') throw new Error('invalid content_updated payload');
          await update(p);
          break;
        }
        case 'viewport_changed':
          options.onViewportChanged?.(msg.payload as any);
          window.setTimeout(redraw, 200);
          break;
        case 'drag_targets':
        case 'drag_move':
        case 'drag_end':
          editing.onDragMessage(msg.type, msg.payload);
          break;
      }
    } catch (err) {
      send('render_error', { message: err instanceof Error ? err.message : String(err), type: msg.type });
    }
  };

  /** Block under an element. Inside a synchronised block, the block itself. */
  function findBlock(target: EventTarget | null): HTMLElement | null {
    const found = target instanceof Element ? target.closest<HTMLElement>('[data-epic-block-id]') : null;
    for (let el = found; el; el = el.parentElement?.closest<HTMLElement>('[data-epic-block-id]') ?? null)
      if (locked[el.getAttribute('data-epic-block-id')!]) return el;
    return found;
  }
  const onClick = (e: MouseEvent) => {
    const target = innerTarget(e);
    if (editing.ownsClick(target)) {
      e.preventDefault();
      return;
    }
    const anchor = target instanceof Element ? target.closest('a[href]') : null;
    const block = findBlock(target);
    if (block) {
      e.preventDefault();
      e.stopPropagation();
      const id = block.getAttribute('data-epic-block-id');
      select(id);
      send('block_selected', { blockId: id, field: target instanceof Element ? target.closest('[data-epic-field]')?.getAttribute('data-epic-field') ?? null : null });
      editing.write(target, block, e);
    } else if (anchor && options.interceptNavigation !== false) {
      const href = (anchor as HTMLAnchorElement).href;
      const url = new URL(href, window.location.href);
      e.preventDefault();
      if (url.origin === window.location.origin) send('navigate', { path: url.pathname });
    }
  };
  const onMove = (e: MouseEvent) => {
    const el = editing.dragging ? null : findBlock(innerTarget(e));
    place(hover, el && el.getAttribute('data-epic-block-id') !== selected ? el : null);
  };
  const onLeave = () => place(hover, null);

  window.addEventListener('message', onMessage);
  document.addEventListener('click', onClick, true);
  document.addEventListener('mousemove', onMove, { passive: true });
  document.addEventListener('mouseleave', onLeave);
  window.addEventListener('resize', redraw);
  window.addEventListener('scroll', redraw, { passive: true });
  const savedScroll = sessionStorage.getItem('epic_preview_scroll');
  if (savedScroll) {
    sessionStorage.removeItem('epic_preview_scroll');
    window.setTimeout(() => window.scrollTo(0, Number(savedScroll)), 50);
  }
  document.documentElement.setAttribute('data-epic-preview', 'true');
  send('bridge_ready', { incremental: !!options.incremental, bridgeVersion: BRIDGE_VERSION, framework: options.framework ?? null, path: window.location.pathname,
    space: options.space, siteBlocks: options.siteBlocks, features: ['editing'] });

  return {
    sessionId,
    get context() {
      return ctx;
    },
    get rejected() {
      return rejected;
    },
    select: (id) => select(id, true),
    refresh: redraw,
    destroy() {
      window.removeEventListener('message', onMessage);
      document.removeEventListener('click', onClick, true);
      document.removeEventListener('mousemove', onMove);
      document.removeEventListener('mouseleave', onLeave);
      window.removeEventListener('resize', redraw);
      window.removeEventListener('scroll', redraw);
      editing.destroy();
      hover.remove();
      selection.remove();
    },
  };
}
