// Offline regression test; its synthetic results must never enter the acceptance report.
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

test('IA2 grades site and page proposals, then reads all drafts after partial edits', async t => {
  const dir = mkdtempSync(join(tmpdir(), 'ia2-'));
  const args = process.argv;
  t.after(() => {
    process.argv = args;
    rmSync(dir, { recursive: true, force: true });
  });
  writeFileSync(join(dir, 'login.json'), JSON.stringify({ users: { admin: {} } }));
  process.argv = ['node', 'ia2.mjs', join(dir, 'login.json'), dir];
  let pages, pending;
  t.mock.method(globalThis, 'fetch', async (url, opts) => {
    const path = new URL(url).pathname;
    const body = opts.body && JSON.parse(opts.body);
    if (path.endsWith('/login')) return Response.json({ csrfToken: 'test' });
    if (path.endsWith('/create') || path.endsWith('/consent')) return Response.json({});
    if (path.endsWith('/duplicate')) return Response.json({ space: { slug: body.slug } });
    if (path.includes('/streams/')) return new Response('data: {"type":"site"}\n\ndata: {"type":"done"}\n\n');
    if (path.endsWith('/chat')) {
      const first = body.messages.length === 1;
      const a = path.includes('ferrand');
      const brief = body.messages[0].content;
      pending = ['hero', 'cards', 'map', 'faq'].map((component, id) => ({
        id, type: 'page', path: `/${id}`, name: component,
        fields: { body: [{ component }], title: id ? '' : brief },
      }));
      if (first && a) pending[0].fields.title = brief.replace('démoussage', '');
      const key = first && !a ? 'site' : 'preview';
      return Response.json({ reply: 'OK', plan: { id: 'test', [key]: { pages: first ? pending : pending.slice(0, 1) } } });
    }
    if (path.endsWith('/apply')) {
      pages = pending;
      return Response.json({ applied: [{}], failed: null });
    }
    if (path.endsWith('/contents')) return Response.json({ data: pages });
    if (path.includes('/contents/')) return Response.json({ document: pages.at(Number(path.split('/').pop())) });
    throw new Error(path);
  });
  await import('./ia2.mjs');
  const { a, b } = JSON.parse(readFileSync(join(dir, 'ia2-results.json')));
  assert.equal(a.correctionsNeeded, 1);
  assert.equal(b.correctionsNeeded, 0);
  for (const result of [a, b]) {
    assert.equal(result.turns[0].previewPages, 4);
    assert.equal(result.turns.at(-1).previewPages, 1);
    assert.equal(result.accepted, true);
    assert.ok(result.checksAfterTaste.every(check => check.ok));
  }
});
