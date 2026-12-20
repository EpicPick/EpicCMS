// Turns the fields of a `site_theme` global (palette, fonts, shapes, effects, motion)
// into CSS custom properties and root classes. No DOM and no dependency: the demo
// site, the SSR demo and the admin preview all call it. Every value is checked
// against a fixed list or a hex pattern, so content can never inject CSS.
// The rules that use these classes live in theme.css.

export const FONTS = {
  grotesk: 'system-ui, -apple-system, "Segoe UI Variable Display", "Segoe UI", "Helvetica Neue", Arial, sans-serif',
  serif: '"Iowan Old Style", "Palatino Linotype", Palatino, "Book Antiqua", Georgia, serif',
  didone: 'Didot, "Bodoni 72", "Bodoni MT", "Noto Serif Display", "Times New Roman", serif',
  condensed: 'Bahnschrift, "DIN Alternate", "DIN Condensed", "Arial Narrow", "Roboto Condensed", sans-serif',
  mono: 'ui-monospace, "Cascadia Code", "SF Mono", Menlo, Consolas, monospace',
  rounded: 'ui-rounded, "SF Pro Rounded", "Arial Rounded MT Bold", Nunito, "Varela Round", system-ui, sans-serif',
  slab: 'Rockwell, "Rockwell Nova", "Roboto Slab", "DejaVu Serif", Cambria, Georgia, serif',
  humanist: 'Optima, Candara, "Gill Sans", "Noto Sans", "Trebuchet MS", sans-serif',
};

export const CHOICES = {
  mood: ['light', 'dark'],
  shape: ['soft', 'sharp', 'round'],
  hero: ['split', 'centered', 'oversized', 'editorial'],
  effect: ['none', 'aurora', 'grid', 'orbits', 'stripes', 'spotlight'],
  texture: ['none', 'dots', 'grid', 'grain', 'lines'],
  cards: ['elevated', 'outline', 'filled', 'brutal', 'glass'],
  motion: ['subtle', 'none', 'lively', 'bold'],
  headings: ['normal', 'uppercase', 'italic'],
  display_font: Object.keys(FONTS),
  body_font: ['grotesk', 'serif', 'humanist', 'rounded', 'mono'],
};

const DEFAULTS = {
  light: { background: '#faf8f4', ink: '#1b1a22', accent: '#3d5afe', accent_2: '#ff7a59' },
  dark: { background: '#0f1016', ink: '#f2f0ea', accent: '#8b7bff', accent_2: '#3ee6b5' },
};

const choice = (theme, key) => (CHOICES[key].includes(theme?.[key]) ? theme[key] : CHOICES[key][0]);

function hex(value, fallback) {
  const m = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(String(value || ''));
  if (!m) return fallback;
  const h = m[1].length === 3 ? [...m[1]].map((c) => c + c).join('') : m[1];
  return `#${h.toLowerCase()}`;
}

function luminance(color) {
  const [r, g, b] = [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16) / 255)
    .map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** Text colour readable on `color`. */
export function onColor(color) {
  return luminance(color) > 0.36 ? '#111111' : '#ffffff';
}

/** Normalised theme: every key present, every value allowed. */
export function resolveTheme(theme) {
  const mood = choice(theme, 'mood');
  const colors = Object.fromEntries(Object.entries(DEFAULTS[mood]).map(([k, v]) => [k, hex(theme?.[k], v)]));
  return { ...Object.fromEntries(Object.keys(CHOICES).map((k) => [k, choice(theme, k)])), ...colors };
}

/** Classes for the root element (`<html>`). */
export function themeClasses(theme) {
  const t = resolveTheme(theme);
  return ['epic-theme', `t-mood-${t.mood}`, `t-shape-${t.shape}`, `t-hero-${t.hero}`, `t-fx-${t.effect}`,
    `t-tex-${t.texture}`, `t-cards-${t.cards}`, `t-motion-${t.motion}`, `t-head-${t.headings}`, `t-display-${t.display_font}`];
}

/** Validated properties for inline styles and stylesheets. */
export function themeVariables(theme) {
  const t = resolveTheme(theme);
  return {
    '--t-bg': t.background, '--t-ink': t.ink, '--t-accent': t.accent, '--t-accent-2': t.accent_2,
    '--on-accent': onColor(t.accent), '--on-accent-2': onColor(t.accent_2),
    '--t-display': FONTS[t.display_font], '--t-body': FONTS[t.body_font],
  };
}

/** Custom properties for `selector` (`:root` by default). */
export function themeCss(theme, selector = ':root') {
  const vars = themeVariables(theme);
  return `${selector}{${Object.entries(vars).map(([k, v]) => `${k}:${v}`).join(';')}}`;
}
