import { build } from 'esbuild';

await build({
  entryPoints: ['richtext.js', 'component-preview.js'],
  outdir: 'generated',
  bundle: true,
  minify: true,
  target: 'es2020',
});
