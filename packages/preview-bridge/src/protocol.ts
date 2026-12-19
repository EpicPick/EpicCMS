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
  | 'viewport_changed';

/** Messages the site accepts from the editor. */
export const EDITOR_TO_SITE: ReadonlySet<MessageType> = new Set([
  'editor_init',
  'select_block',
  'highlight_block',
  'scroll_to_block',
  'content_updated',
  'viewport_changed',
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
}

export interface ContentUpdatedPayload {
  document: Document;
  revision: number;
  /** true once the draft has been saved server-side (new revision). */
  saved: boolean;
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
