import { blocks, renderFooter } from './render.js';

const config = import('./config.local.js').catch(() => import('./config.example.js'));
const root = document.querySelector('#example');
const rich = text => ({ type: 'doc', content: [{ type: 'paragraph', content: [{ type: 'text', text }] }] });
const image = { assetId: 'wood' };
const link = { kind: 'url', url: '/', label: 'Découvrir l’atelier' };
const card = { title: 'Mobilier sur mesure', body: 'Du premier croquis aux finitions, chaque pièce est façonnée dans notre atelier lyonnais.', image, link };
const hero = { eyebrow: 'Atelier Lumen · Lyon', title: 'Le bois au quotidien', description: rich('Des meubles en bois massif, conçus pour traverser les générations.'), image, cta: link };
const faq_item = { question: 'Où sont fabriqués vos meubles ?', answer: rich('Nous réalisons chaque pièce dans notre atelier à Lyon.') };
const text = { heading: 'Notre savoir-faire', body: rich('Nous sélectionnons chaque plateau de chêne pour son grain, sa teinte et la singularité de ses veines.') };
const examples = {
  hero, card, text, faq_item,
  media: { image, caption: 'Dans les coulisses de l’atelier' },
  cards: { heading: 'Nos métiers', columns: '2', items: [
    { component: 'card', id: 'a', fields: card },
    { component: 'card', id: 'b', fields: { ...card, title: 'Restauration', body: 'Nous donnons une seconde vie à vos meubles de famille.' } },
  ] },
  faq: { heading: 'Questions fréquentes', items: [{ component: 'faq_item', id: 'a', fields: faq_item },
    { component: 'faq_item', id: 'b', fields: { question: 'Comment demander un devis ?', answer: rich('Envoyez-nous les dimensions et une description de votre projet.') } }] },
};
const refs = { assets: { wood: { url: '/example-image.png', alt: 'Atelier Lumen' } } };
root.addEventListener('click', event => {
  if (event.target.closest('a')) event.preventDefault();
});
window.addEventListener('message', async function showExample(event) {
  if (event.source !== parent || event.data?.type !== 'epic:example') return;
  const origin = new URL((await config).default.cms).origin;
  if (event.origin !== origin) return;
  window.removeEventListener('message', showExample);
  const { key } = event.data;
  if (typeof key !== 'string') return;
  if (key === 'footer') {
    root.className = 'site-footer';
    renderFooter(root, { content: { tagline: 'Atelier Lumen — ébénisterie à Lyon', contact_email: 'bonjour@atelier-lumen.example' } });
  } else {
    const component = key === 'page' ? 'hero' : key === 'article' ? 'text' : key;
    if (!Object.hasOwn(examples, component)) return;
    root.replaceChildren(...blocks([{ component, id: 'example', fields: examples[component] }], refs));
    if (key === 'faq_item') root.querySelector('details').open = true;
  }
  const notify = () => parent.postMessage({
    type: 'epic:example-ready', key, height: root.getBoundingClientRect().height,
  }, origin);
  // The host keeps the frame hidden until this acknowledgement. Some browsers
  // suspend ResizeObserver callbacks while the frame has no layout.
  notify();
  new ResizeObserver(notify).observe(root);
});
