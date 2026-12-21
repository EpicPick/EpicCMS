// Custom fields (protocol epiccms.field v1): a page of your site edits one value inside
// the EpicCMS inspector. Framework-agnostic, no runtime dependency, no token involved.
export const FIELD_PROTOCOL = 'epiccms.field';
export const FIELD_VERSION = 1;

export interface FieldInit<T = unknown, S = unknown> {
  /** Current value, or null when the field is empty. */
  value: T | null;
  /** `settings` of the field in the component schema, or null. */
  settings: S | null;
  key: string;
  label: string;
  locale: string;
  readonly: boolean;
}

export interface FieldOptions<T> {
  /** Address of EpicCMS: messages from any other origin are ignored. */
  cms: string;
  /** Called when the value changes outside this page (undo, redo…). */
  onValue?: (value: T | null) => void;
}

export interface FieldConnection<T, S> extends FieldInit<T, S> {
  /** Saves a JSON value in the draft; null empties the field. */
  set(value: T | null): void;
}

/** Announces the page to the editor, waits for the value, then follows the page height. */
export function connectField<T = unknown, S = unknown>({ cms, onValue }: FieldOptions<T>): Promise<FieldConnection<T, S>> {
  const origin = new URL(cms).origin;
  const post = (type: string, payload: unknown = {}) =>
    window.parent.postMessage({ protocol: FIELD_PROTOCOL, version: FIELD_VERSION, type, payload }, origin);
  return new Promise((resolve) => {
    let connected = false;
    window.addEventListener('message', (event: MessageEvent) => {
      const message = event.data;
      if (event.origin !== origin || event.source !== window.parent
        || message?.protocol !== FIELD_PROTOCOL || message.version !== FIELD_VERSION) return;
      if (message.type === 'init' && !connected) {
        connected = true;
        const resize = () => post('resize', { height: Math.ceil(document.documentElement.getBoundingClientRect().height) });
        new ResizeObserver(resize).observe(document.documentElement);
        resolve({ ...(message.payload as FieldInit<T, S>), set: (value) => post('change', { value }) });
      } else if (message.type === 'value') onValue?.(message.payload.value);
    });
    post('ready');
  });
}
