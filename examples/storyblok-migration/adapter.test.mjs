import { test } from 'node:test';
import assert from 'node:assert/strict';
import { editable, toStory } from './adapter.mjs';

const page = {
  id: 'page', name: 'Accueil', type: 'landing', locale: 'fr-FR', path: '/fr/accueil',
  content: {
    body: [{ id: 'block', component: 'hero', fields: {
      main_title: 'Accueil', photo: { assetId: 'image', alt: 'Photo' },
      next: { kind: 'content', contentId: 'other' },
      copy: { type: 'doc', content: [{ type: 'paragraph', content: [
        { type: 'link', contentId: 'other', content: [{ type: 'text', text: 'Lire', marks: ['bold'] }] }
      ] }] }
    } }],
    related: [{ contentId: 'other' }]
  },
  references: { assets: { image: { id: 'image', url: '/media/1' } }, contents: { other: { path: '/suite' } } }
};

test('existing renderers receive mapped fields, blocks and resolved references', () => {
  const original = structuredClone(page);
  const story = toStory(page, { mapping: { hero_banner: 'hero' }, fields: { hero: { main_title: 'mainTitle' } } });
  assert.equal(story.full_slug, 'fr/accueil');
  const [blok] = story.content.body;
  assert.equal(blok.component, 'hero_banner');
  assert.equal(blok.mainTitle, 'Accueil');
  assert.deepEqual(editable(blok), { 'data-epic-block-id': 'block' });
  assert.equal(blok.photo.filename, '/media/1');
  assert.equal(blok.next.cached_url, 'suite');
  assert.deepEqual(story.content.related, ['other']);
  const marks = blok.copy.content[0].content[0].marks;
  assert.equal(marks[0].type, 'bold');
  assert.equal(marks[1].attrs.href, '/suite');
  assert.deepEqual(page, original);
});

test('missing references never trigger a request or invent a link', () => {
  const [blok] = toStory({ ...page, references: {} }).content.body;
  assert.equal(blok.next, null);
  assert.equal(blok.photo, null);
  assert.deepEqual(blok.copy.content[0].content[0].marks, [{ type: 'bold' }]);
  assert.throws(() => toStory(page, { mapping: { a: 'hero', b: 'hero' } }), /Ambiguous/);
});
