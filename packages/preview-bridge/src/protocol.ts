/**
 * Preview protocol `epiccms.preview` v1 — mirrored from
 * crates/shared-contracts/src/preview.rs.
 */
export const PROTOCOL = 'epiccms.preview';
export const VERSION = 1;

export type MessageType =
  | 'bridge_ready'
  | 'editor_init'
  | 'select_block'
  | 'block_selected'
  | 'highlight_block'
  | 'scroll_to_block'
  | 'content_updated'
  | 'render_complete'
  | 'render_error'
  | 'navigate'
  | 'viewport_changed'
  | 'drag_started'
  | 'drag_targets'
  | 'drag_move'
  | 'drag_end'
  | 'block_dropped'
  | 'block_command'
  | 'text_edited';

/** Messages the site accepts from the editor. */
export const EDITOR_TO_SITE: ReadonlySet<MessageType> = new Set([
  'editor_init',
  'select_block',
  'highlight_block',
  'scroll_to_block',
  'content_updated',
  'viewport_changed',
  'drag_targets',
  'drag_move',
  'drag_end',
]);

export interface Envelope<P = unknown> {
  protocol: typeof PROTOCOL;
  version: typeof VERSION;
  sessionId: string;
  type: MessageType;
  requestId?: string;
  payload: P;
}

/** A content block as stored by EpicCMS. */
export interface Block {
  id: string;
  component: string;
  schemaVersion: number;
  fields: Record<string, unknown>;
}

export interface Document {
  component: string;
  schemaVersion: number;
  fields: Record<string, unknown>;
  seo?: Record<string, unknown>;
}

export interface EditorInitPayload {
  token: string;
  space: string;
  contentId: string;
  locale: string;
  revision: number;
  apiBase: string;
  document: Document;
  selectedBlockId?: string | null;
  /** Present when the editor accepts changes made in the page itself. */
  editing?: Editing;
  locked?: LockedBlocks;
}

/** A plain text field that can be written in the page. */
export interface TextField {
  /** Text shown while the field is empty; never saved. */
  placeholder: string;
  multiline: boolean;
  /** Rich text: `value` is the document tree of the CMS, never HTML. */
  rich?: boolean;
}

export interface Editing {
  /** Component key -> text fields. */
  textFields: Record<string, Record<string, TextField>>;
}

/** Synchronised blocks of the page (id -> name): moved as a whole, edited at the source. */
export type LockedBlocks = Record<string, string>;

/** A list of blocks that accepts what is being dragged. */
export interface DropList {
  parentId: string | null;
  field: string;
  blocks: string[];
}

export interface DragTargetsPayload {
  /** null when the block comes from the editor's library. */
  blockId: string | null;
  label: string;
  lists: DropList[];
}

export type BlockCommand = 'insert_after' | 'duplicate' | 'save' | 'delete' | 'undo' | 'redo';

export interface ContentUpdatedPayload {
  document: Document;
  revision: number;
  /** true once the draft has been saved server-side (new revision). */
  saved: boolean;
  locked?: LockedBlocks;
}

export function isEnvelope(v: unknown): v is Envelope {
  if (!v || typeof v !== 'object') return false;
  const e = v as Record<string, unknown>;
  return (
    e.protocol === PROTOCOL &&
    e.version === VERSION &&
    typeof e.sessionId === 'string' &&
    typeof e.type === 'string' &&
    typeof e.payload === 'object' &&
    e.payload !== null
  );
}
