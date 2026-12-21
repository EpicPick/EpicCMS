import { build } from 'esbuild';

await build({
  entryPoints: ['richtext.js', 'component-preview.js', 'api-explorer.js', 'review.js', 'client-review.js'],
  outdir: 'generated',
  bundle: true,
  loader: { '.css': 'text' },
  minify: true,
  target: 'es2020',
});
