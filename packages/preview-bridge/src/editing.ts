/**
 * Editing in the page: block toolbar, drag and drop, and plain texts written in place.
 *
 * The page never changes its own content. It tells the editor what the person did, the
 * editor applies it with the CMS rules and sends the new document back. The editor also
 * decides which lists accept the dragged block (`drag_targets`).
 */
import type {
  Block, BlockCommand, Document, DragTargetsPayload, DropList, Editing, LockedBlocks, MessageType, TextField,
} from './protocol.js';
import { read as readRich, rootOf, safeHref, same, type RichNode } from './richtext.js';

const COLOR = '#5b4bff';
const TOP = '2147483647';
/** Pointer travel that turns a press into a drag, in CSS pixels. */
const DRAG_THRESHOLD = 6;
const SCROLL_EDGE = 70;

type Styles = Partial<CSSStyleDeclaration>;

function make<K extends keyof HTMLElementTagNameMap>(tag: K, styles: Styles, attrs: Record<string, string> = {}): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  Object.assign(el.style, styles);
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, v);
  return el;
}

const ICONS: Record<string, string> = {
  duplicate: 'M8 8h12v12H8z M4 16V4h12',
  save: 'M6 3h12v18l-6-4-6 4z',
  delete: 'M4 7h16 M9 7V4h6v3 M6 7l1 13h10l1-13',
};

function icon(path: string): SVGSVGElement {
  const ns = 'http://www.w3.org/2000/svg';
  const svg = document.createElementNS(ns, 'svg');
  for (const [k, v] of Object.entries({ viewBox: '0 0 24 24', width: '14', height: '14', fill: 'none', stroke: 'currentColor', 'stroke-width': '2', 'aria-hidden': 'true' }))
    svg.setAttribute(k, v);
  const p = document.createElementNS(ns, 'path');
  p.setAttribute('d', path);
  svg.append(p);
  return svg;
}

export interface Slot {
  list: DropList;
  index: number;
  /** Line drawn in the page, in viewport coordinates. */
  x1: number; y1: number; x2: number; y2: number;
}

interface Box { left: number; top: number; right: number; bottom: number }

/** Whether two neighbours sit side by side rather than one above the other. */
function sideBySide(a: Box, b: Box): boolean {
  const overlap = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top);
  return overlap > Math.min(a.bottom - a.top, b.bottom - b.top) / 2;
}

/** Insertion lines of a list, from the boxes of its blocks (`null`: not rendered). */
export function slotsOf(list: DropList, boxes: (Box | null)[], container: Box): Slot[] {
  const shown = boxes.map((box, index) => ({ box, index })).filter((b): b is { box: Box; index: number } => !!b.box);
  if (!shown.length) {
    const y = (container.top + container.bottom) / 2;
    return [{ list, index: boxes.length, x1: container.left, y1: y, x2: container.right, y2: y }];
  }
  const slots: Slot[] = [];
  shown.forEach(({ box, index }, i) => {
    const prev = shown[i - 1]?.box;
    const next = shown[i + 1]?.box;
    const afterPrev = !!prev && sideBySide(prev, box);
    const beforeNext = !!next && sideBySide(box, next);
    const row = afterPrev || beforeNext;
    const line = (at: number, position: number) => slots.push(row
      ? { list, index: position, x1: at, y1: box.top, x2: at, y2: box.bottom }
      : { list, index: position, x1: box.left, y1: at, x2: box.right, y2: at });
    if (row) line(afterPrev ? (prev!.right + box.left) / 2 : box.left, index);
    else line(prev ? (prev.bottom + box.top) / 2 : box.top, index);
    // the end of a row, and the end of the list
    if (!next || (row && !beforeNext)) line(row ? box.right : box.bottom, index + 1);
  });
  return slots;
}

/** Closest insertion line to a point. */
export function closest(slots: Slot[], x: number, y: number): Slot | null {
  let best: Slot | null = null;
  let min = Infinity;
  for (const s of slots) {
    const dx = Math.max(s.x1 - x, 0, x - s.x2);
    const dy = Math.max(s.y1 - y, 0, y - s.y2);
    const d = Math.hypot(dx, dy);
    if (d < min) { min = d; best = s; }
  }
  return best;
}

function findBlockById(value: unknown, id: string): Block | null {
  if (!value || typeof value !== 'object') return null;
  const o = value as Record<string, unknown>;
  if (o.id === id && typeof o.component === 'string') return o as unknown as Block;
  for (const v of Object.values(o)) {
    const b = findBlockById(v, id);
    if (b) return b;
  }
  return null;
}

const collapse = (s: string) => s.replace(/\s+/g, ' ').trim();

interface Deps {
  send(type: MessageType, payload?: Record<string, unknown>): void;
  blockElement(id: string | null): HTMLElement | null;
  findBlock(target: EventTarget | null): HTMLElement | null;
  innerTarget(e: Event): EventTarget | null;
  selected(): string | null;
  document(): Document | null;
  locked(): LockedBlocks;
  /** Draw the selection again, once a drag is over. */
  refresh(): void;
  /** A text edit ended: the page may be redrawn again. */
  onFinished(): void;
}

interface Drag { blockId: string | null; label: string; lists: DropList[]; x: number; y: number; slot: Slot | null }
interface Writing { el: HTMLElement; id: string; field: string; def: TextField; original: string; sent: string; timer: number; before: Node[] }

export function createEditing(deps: Deps) {
  let config: Editing | null = null;
  let drag: Drag | null = null;
  let press: { id: string; x: number; y: number; label: string } | null = null;
  let text: Writing | null = null;
  let suppressClick = false;
  let frame = 0;
  const { send } = deps;

  // ---------------------------------------------------------------- toolbar

  const bar = make('div', {
    position: 'absolute', display: 'none', alignItems: 'center', gap: '1px', zIndex: TOP, background: COLOR, color: '#fff',
    borderRadius: '7px', padding: '2px', font: '600 12px/1 system-ui, sans-serif', boxShadow: '0 4px 14px rgba(20,16,60,.28)', whiteSpace: 'nowrap',
  }, { 'data-epic-overlay': 'toolbar', role: 'toolbar', 'aria-label': 'Bloc' });
  const reset: Styles = {
    all: 'unset', boxSizing: 'border-box', display: 'inline-flex', alignItems: 'center', justifyContent: 'center', gap: '6px',
    height: '26px', minWidth: '26px', padding: '0 6px', borderRadius: '5px', cursor: 'pointer', color: 'inherit',
  };
  const grip = make('button', { ...reset, cursor: 'grab', touchAction: 'none' },
    { type: 'button', 'data-epic-grip': '', title: 'Glisser pour déplacer', 'aria-label': 'Glisser pour déplacer' });
  const dots = make('span', { letterSpacing: '-2px', opacity: '.8' }, { 'aria-hidden': 'true' });
  dots.textContent = '⋮⋮';
  const gripLabel = make('span', {});
  grip.append(dots, gripLabel);
  bar.append(grip);
  const command = (name: BlockCommand) => send('block_command', { command: name, blockId: deps.selected() });
  const button = (name: BlockCommand, title: string) => {
    const b = make('button', reset, { type: 'button', title, 'aria-label': title, 'data-epic-command': name });
    b.append(icon(ICONS[name]));
    b.addEventListener('mouseenter', () => { b.style.background = 'rgba(255,255,255,.2)'; });
    b.addEventListener('mouseleave', () => { b.style.background = 'transparent'; });
    b.addEventListener('click', () => command(name));
    bar.append(b);
    return b;
  };
  button('duplicate', 'Dupliquer');
  const save = button('save', 'Enregistrer ce bloc');
  button('delete', 'Supprimer');
  const plus = make('button', {
    ...reset, position: 'absolute', display: 'none', zIndex: TOP, background: COLOR, color: '#fff', borderRadius: '50%', width: '28px', height: '28px',
    padding: '0', font: '600 18px/1 system-ui, sans-serif', boxShadow: '0 4px 14px rgba(20,16,60,.28)',
  }, { type: 'button', 'data-epic-overlay': 'insert', title: 'Ajouter un bloc ici', 'aria-label': 'Ajouter un bloc ici' });
  plus.textContent = '+';
  plus.addEventListener('click', () => command('insert_after'));
  const marker = make('div', {
    position: 'fixed', display: 'none', zIndex: TOP, background: COLOR, borderRadius: '3px', pointerEvents: 'none', boxShadow: '0 0 0 3px rgba(91,75,255,.25)',
  }, { 'data-epic-overlay': 'drop' });
  const ghost = make('div', {
    position: 'fixed', display: 'none', zIndex: TOP, pointerEvents: 'none', background: COLOR, color: '#fff', borderRadius: '7px', padding: '7px 11px',
    font: '600 12px/1 system-ui, sans-serif',
  }, { 'data-epic-overlay': 'ghost' });
  document.body.append(bar, plus, marker, ghost);

  // formatting of the rich text being written
  const format = make('div', {
    position: 'absolute', display: 'none', alignItems: 'center', gap: '1px', zIndex: TOP, background: '#1d1a2b', color: '#fff', borderRadius: '7px', padding: '2px',
    font: '600 13px/1 system-ui, sans-serif', boxShadow: '0 4px 14px rgba(20,16,60,.28)',
  }, { 'data-epic-overlay': 'format', role: 'toolbar', 'aria-label': 'Mise en forme' });
  const address = make('input', { all: 'unset', display: 'none', width: '190px', padding: '0 8px', height: '26px', font: '500 12px/26px system-ui, sans-serif', color: '#fff' } as Styles,
    { type: 'text', placeholder: 'https://… ou /page, puis Entrée', 'aria-label': 'Adresse du lien' });
  let range: Range | null = null;
  const selectionOf = (el: HTMLElement): Selection | null => {
    const root = el.getRootNode() as any;
    return typeof root.getSelection === 'function' ? root.getSelection() : window.getSelection();
  };
  const exec = (name: string, value?: string) => {
    document.execCommand('styleWithCSS', false, 'false');
    document.execCommand(name, false, value);
    onInput();
  };
  const tool = (label: string, title: string, run: () => void, styles: Styles = {}) => {
    const b = make('button', { ...reset, ...styles }, { type: 'button', title, 'aria-label': title });
    b.textContent = label;
    b.addEventListener('mousedown', (e) => e.preventDefault()); // keep the selection
    b.addEventListener('click', run);
    format.append(b);
  };
  const within = (tag: string) => {
    let n = text ? selectionOf(text.el)?.anchorNode ?? null : null;
    for (; n && n !== text!.el; n = n.parentNode) if ((n as Element).tagName === tag) return true;
    return false;
  };
  tool('G', 'Gras', () => exec('bold'), { fontWeight: '800' });
  tool('I', 'Italique', () => exec('italic'), { fontStyle: 'italic' });
  tool('T', 'Intertitre', () => exec('formatBlock', within('H3') ? 'p' : 'h3'));
  tool('•', 'Liste à puces', () => exec('insertUnorderedList'));
  tool('1.', 'Liste numérotée', () => exec('insertOrderedList'));
  tool('🔗', 'Lien', () => {
    if (within('A')) return exec('unlink');
    const sel = text && selectionOf(text.el);
    if (!sel?.rangeCount || sel.isCollapsed) return;
    range = sel.getRangeAt(0).cloneRange();
    address.style.display = 'inline-block';
    address.value = '';
    address.focus();
  });
  const closeAddress = (apply: boolean) => {
    const w = text;
    address.style.display = 'none';
    if (!w || !range) return;
    w.el.focus({ preventScroll: true });
    const sel = selectionOf(w.el);
    sel?.removeAllRanges();
    sel?.addRange(range);
    range = null;
    if (apply && safeHref(address.value)) exec('createLink', address.value.trim());
  };
  address.addEventListener('keydown', (e) => {
    e.stopPropagation();
    if (e.key === 'Enter' || e.key === 'Escape') {
      e.preventDefault();
      closeAddress(e.key === 'Enter');
    }
  });
  address.addEventListener('blur', () => { if (address.style.display !== 'none') finish(); });
  format.append(address);
  document.body.append(format);
  const inOverlay = (t: EventTarget | null) => t instanceof Node && (bar.contains(t) || plus.contains(t) || format.contains(t));
  const placeFormat = () => {
    if (!text?.def.rich) {
      format.style.display = 'none';
      return;
    }
    const r = text.el.getBoundingClientRect();
    Object.assign(format.style, { display: 'inline-flex', top: `${r.bottom + window.scrollY + 8}px`, left: `${Math.max(4, r.left + window.scrollX)}px` });
  };

  function redraw(el: HTMLElement | null, label: string) {
    placeFormat();
    if (!config || !el || drag) {
      bar.style.display = 'none';
      plus.style.display = 'none';
      return;
    }
    const r = el.getBoundingClientRect();
    gripLabel.textContent = label;
    bar.style.display = 'inline-flex';
    save.style.display = deps.locked()[deps.selected() ?? ''] ? 'none' : 'inline-flex'; // already saved
    // above the block, or stuck to the top of the window while the block is taller
    const top = Math.max(r.top - 36, Math.min(6, r.bottom - 36));
    const left = Math.min(Math.max(r.left - 4, 4), Math.max(4, document.documentElement.clientWidth - bar.offsetWidth - 4));
    Object.assign(bar.style, { top: `${Math.max(0, top + window.scrollY)}px`, left: `${left + window.scrollX}px` });
    Object.assign(plus.style, {
      display: 'inline-flex', top: `${r.bottom + window.scrollY - 12}px`, left: `${r.left + r.width / 2 + window.scrollX - 14}px`,
    });
  }

  // ---------------------------------------------------------------- drag and drop

  function start(blockId: string | null, label: string, lists: DropList[] = []) {
    drag = { blockId, label, lists, x: -1, y: -1, slot: null };
    document.documentElement.style.cursor = 'grabbing';
    document.documentElement.style.userSelect = 'none';
    const el = deps.blockElement(blockId);
    if (el) el.style.opacity = '.45';
    ghost.textContent = label;
    redraw(null, '');
    frame = requestAnimationFrame(tick);
  }

  function stop() {
    if (!drag) return;
    const el = deps.blockElement(drag.blockId);
    if (el) el.style.opacity = '';
    cancelAnimationFrame(frame);
    drag = null;
    marker.style.display = 'none';
    ghost.style.display = 'none';
    document.documentElement.style.cursor = '';
    document.documentElement.style.userSelect = '';
    deps.refresh();
  }

  function aim() {
    if (!drag) return;
    const { x, y } = drag;
    const inside = x >= 0 && y >= 0 && x <= window.innerWidth && y <= window.innerHeight;
    const slots = inside ? drag.lists.flatMap((list) => {
      const parent = list.parentId ? deps.blockElement(list.parentId) : document.querySelector<HTMLElement>('main') ?? document.body;
      if (!parent) return [];
      return slotsOf(list, list.blocks.map((id) => deps.blockElement(id)?.getBoundingClientRect() ?? null), parent.getBoundingClientRect());
    }) : [];
    const slot = drag.slot = closest(slots, x, y);
    if (slot) {
      const vertical = slot.x1 === slot.x2;
      Object.assign(marker.style, {
        display: 'block', left: `${slot.x1 - (vertical ? 2 : 0)}px`, top: `${slot.y1 - (vertical ? 0 : 2)}px`,
        width: vertical ? '4px' : `${slot.x2 - slot.x1}px`, height: vertical ? `${slot.y2 - slot.y1}px` : '4px',
      });
    } else marker.style.display = 'none';
    Object.assign(ghost.style, { display: inside ? 'block' : 'none', left: `${x + 14}px`, top: `${y + 14}px` });
    return inside;
  }

  function drop() {
    if (!drag) return;
    aim(); // the pointer may have moved since the last frame
    const { slot, blockId } = drag;
    stop();
    if (slot) send('block_dropped', { blockId, parentId: slot.list.parentId, field: slot.list.field, index: slot.index });
  }

  function tick() {
    if (!drag) return;
    if (aim()) {
      const edge = Math.min(SCROLL_EDGE, window.innerHeight / 5);
      const { y } = drag;
      const speed = y < edge ? y - edge : y > window.innerHeight - edge ? y - (window.innerHeight - edge) : 0;
      if (speed) window.scrollBy({ top: speed / 4, behavior: 'instant' as ScrollBehavior });
    }
    frame = requestAnimationFrame(tick);
  }

  const onPointerDown = (e: PointerEvent) => {
    suppressClick = false;
    if (!config || e.button !== 0 || drag) return;
    const target = deps.innerTarget(e);
    if (target instanceof Node && grip.contains(target)) {
      const id = deps.selected();
      if (id) press = { id, x: e.clientX, y: e.clientY, label: gripLabel.textContent ?? '' };
      return;
    }
    // with a finger, pressing the page scrolls it: only the grip drags
    if (e.pointerType !== 'mouse' || inOverlay(target) || (target instanceof Node && text?.el.contains(target))) return;
    const block = deps.findBlock(target);
    const id = block?.getAttribute('data-epic-block-id');
    if (block && id) press = { id, x: e.clientX, y: e.clientY, label: deps.locked()[id] ?? block.getAttribute('data-epic-component') ?? 'Bloc' };
  };
  const onPointerMove = (e: PointerEvent) => {
    if (!press) return;
    if (!drag && Math.hypot(e.clientX - press.x, e.clientY - press.y) > DRAG_THRESHOLD) {
      finish();
      window.getSelection()?.removeAllRanges();
      start(press.id, press.label);
      send('drag_started', { blockId: press.id });
    }
    if (drag) {
      drag.x = e.clientX;
      drag.y = e.clientY;
      e.preventDefault();
    }
  };
  const onPointerUp = () => {
    if (press && drag) {
      suppressClick = true;
      drop();
    }
    press = null;
  };
  const cancel = () => {
    press = null;
    stop();
  };
  const onDragStart = (e: Event) => {
    if (config) e.preventDefault();
  };

  function onDragMessage(type: MessageType, payload: any) {
    if (!config) return;
    if (type === 'drag_targets') {
      const p = payload as DragTargetsPayload;
      const lists = Array.isArray(p.lists) ? p.lists.filter((l) => l && typeof l.field === 'string' && Array.isArray(l.blocks)) : [];
      if (p.blockId) {
        if (drag?.blockId === p.blockId) drag.lists = lists;
      } else if (!drag) {
        finish();
        start(null, String(p.label ?? ''), lists);
      }
    } else if (drag && drag.blockId === null) {
      if (type === 'drag_move') {
        drag.x = typeof payload.x === 'number' ? payload.x : -1;
        drag.y = typeof payload.y === 'number' ? payload.y : -1;
      } else if (payload.drop === true) drop();
      else stop();
    }
  }

  // ---------------------------------------------------------------- texts in place

  /** Text of the field, or its serialised tree for a rich text. */
  function read(w: Writing): string {
    if (w.def.rich) return JSON.stringify(readRich(w.el));
    const raw = (w.el.innerText ?? '').replace(/\u00a0/g, ' ').replace(/\n$/, '');
    return w.def.multiline ? raw : collapse(raw);
  }

  function flush(w: Writing, value: string) {
    window.clearTimeout(w.timer);
    if (value === w.sent) return;
    w.sent = value;
    send('text_edited', { blockId: w.id, field: w.field, value: w.def.rich ? (value ? JSON.parse(value) : null) : value });
  }

  function finish(restore = false) {
    const w = text;
    if (!w) return;
    // the selected placeholder is not a text the person wrote
    const untouched = w.sent === '' && collapse(w.el.textContent ?? '') === collapse(w.def.placeholder);
    flush(w, restore || untouched ? w.original : read(w));
    if (restore) {
      if (w.def.rich) w.el.replaceChildren(...w.before);
      else w.el.textContent = w.original || w.def.placeholder;
    }
    text = null;
    range = null;
    address.style.display = 'none';
    placeFormat();
    w.el.removeEventListener('paste', onPaste);
    w.el.removeEventListener('input', onInput);
    w.el.removeEventListener('blur', onBlur);
    w.el.removeAttribute('contenteditable');
    w.el.style.outline = '';
    if (w.el.isConnected) w.el.blur();
    deps.onFinished();
  }
  const onInput = () => {
    const w = text;
    if (!w) return;
    window.clearTimeout(w.timer);
    w.timer = window.setTimeout(() => flush(w, read(w)), 180);
    deps.refresh();
  };
  const onBlur = (e: FocusEvent) => {
    if (!(e.relatedTarget instanceof Node && format.contains(e.relatedTarget))) finish();
  };
  /** Only the text is pasted: no foreign markup in the page. */
  const onPaste = (e: ClipboardEvent) => {
    e.preventDefault();
    const value = e.clipboardData?.getData('text/plain') ?? '';
    if (value) document.execCommand('insertText', false, value);
  };

  /** Starts writing when the clicked element shows exactly a plain text of the block. */
  function write(target: EventTarget | null, block: HTMLElement, e: MouseEvent) {
    const id = block.getAttribute('data-epic-block-id');
    const el = target instanceof Element ? target.closest<HTMLElement>('[data-epic-field]') : null;
    if (!config || !id || !el || deps.locked()[id] || el.closest('[data-epic-block-id]') !== block) return;
    const stored = findBlockById(deps.document()?.fields, id);
    const field = el.getAttribute('data-epic-field')!;
    const def = stored ? config.textFields[stored.component]?.[field] : undefined;
    if (!stored || !def) return;
    const current = stored.fields?.[field];
    if (def.rich) return writeRich(el, id, field, def, current as RichNode | undefined, e);
    const value = typeof current === 'string' ? current : '';
    const blank = !value || value === def.placeholder;
    const shown = collapse(el.textContent ?? '');
    if (shown !== collapse(value) && !(blank && !shown)) return;
    finish();
    text = { el, id, field, def, original: blank ? '' : value, sent: blank ? '' : value, timer: 0, before: [] };
    el.setAttribute('contenteditable', 'plaintext-only');
    if (!el.isContentEditable) el.setAttribute('contenteditable', 'true');
    begin(el);
    const selection = window.getSelection();
    if (!selection) return;
    if (blank) {
      selection.selectAllChildren(el);
      return;
    }
    const range = (document as any).caretRangeFromPoint?.(e.clientX, e.clientY) as Range | null | undefined;
    if (range && el.contains(range.startContainer)) {
      selection.removeAllRanges();
      selection.addRange(range);
    }
  }

  function begin(el: HTMLElement) {
    el.style.outline = 'none';
    el.addEventListener('input', onInput);
    el.addEventListener('blur', onBlur);
    el.addEventListener('paste', onPaste);
    el.focus({ preventScroll: true });
  }

  function writeRich(el: HTMLElement, id: string, field: string, def: TextField, current: RichNode | undefined, e: MouseEvent) {
    const shown = readRich(el);
    const empty = !shown.content?.length;
    const blank = !current?.content?.length || (el.textContent ?? '').trim() === def.placeholder;
    if (!(empty && blank) && !same(shown, current ?? { type: 'doc' })) return;
    finish();
    const original = blank ? '' : JSON.stringify(shown);
    text = { el, id, field, def, original, sent: original, timer: 0, before: Array.from(el.childNodes).map((n) => n.cloneNode(true)) };
    if (empty) {
      const p = document.createElement('p');
      p.append(document.createElement('br'));
      rootOf(el).append(p);
    }
    el.setAttribute('contenteditable', 'true');
    document.execCommand('defaultParagraphSeparator', false, 'p');
    begin(el);
    placeFormat();
    if (blank) selectionOf(el)?.selectAllChildren(rootOf(el).firstElementChild ?? el);
    else {
      const r = (document as any).caretRangeFromPoint?.(e.clientX, e.clientY) as Range | null | undefined;
      if (r && el.contains(r.startContainer)) {
        const sel = selectionOf(el);
        sel?.removeAllRanges();
        sel?.addRange(r);
      }
    }
  }

  // ---------------------------------------------------------------- keyboard

  const onKey = (e: KeyboardEvent) => {
    if (!config) return;
    if (drag) {
      if (e.key === 'Escape') {
        e.preventDefault();
        cancel();
      }
      return;
    }
    if (text) {
      if (format.contains(deps.innerTarget(e) as Node | null)) return;
      e.stopPropagation(); // the site's own shortcuts must not react to typing
      if (e.isComposing) return;
      if (e.key === 'Escape' || (e.key === 'Enter' && !text.def.multiline && !text.def.rich)) {
        e.preventDefault();
        finish(e.key === 'Escape');
      }
      return;
    }
    const target = deps.innerTarget(e);
    if (target instanceof Element && target.closest('input, textarea, select, [contenteditable]')) return;
    const mod = e.ctrlKey || e.metaKey;
    const key = e.key.toLowerCase();
    let name: BlockCommand | null = null;
    if (mod && key === 'z') name = e.shiftKey ? 'redo' : 'undo';
    else if (mod && key === 'y') name = 'redo';
    else if (mod && key === 'd' && deps.selected()) name = 'duplicate';
    else if (e.key === 'Delete' && deps.selected()) name = 'delete';
    if (name) {
      e.preventDefault();
      command(name);
    }
  };

  const listeners: [string, (e: any) => void][] = [
    ['pointerdown', onPointerDown], ['pointermove', onPointerMove], ['pointerup', onPointerUp],
    ['pointercancel', cancel], ['dragstart', onDragStart], ['keydown', onKey],
  ];
  for (const [name, fn] of listeners) document.addEventListener(name, fn, true);

  return {
    get enabled() { return !!config; },
    get dragging() { return !!drag; },
    get writing() { return !!text; },
    enable(value: Editing | null) {
      config = value && value.textFields && typeof value.textFields === 'object' ? value : null;
    },
    /** Clicks on the toolbar, in the text being written, or that end a drag. */
    ownsClick(target: EventTarget | null) {
      if (suppressClick) {
        suppressClick = false;
        return true;
      }
      return inOverlay(target) || (target instanceof Node && !!text?.el.contains(target));
    },
    redraw,
    write,
    onDragMessage,
    destroy() {
      finish();
      stop();
      for (const [name, fn] of listeners) document.removeEventListener(name, fn, true);
      [bar, plus, marker, ghost, format].forEach((el) => el.remove());
    },
  };
}
