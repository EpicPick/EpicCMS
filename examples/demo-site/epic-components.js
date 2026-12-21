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
const item = (component, fields, id) => ({ component, id: id || component + Math.random().toString(36).slice(2, 7), fields });
const stat_item = { value: '35 ans', label: "d'expérience" };
const step_item = { title: 'Le rendez-vous', body: 'Nous visitons votre intérieur et écoutons votre projet.' };
const timeline_item = { date: '1987', title: "Création de l'atelier", body: 'Jean Lumen ouvre son premier établi à la Croix-Rousse.' };
const column_item = { heading: 'Matériaux', body: rich('Chêne, noyer et frêne issus de forêts gérées durablement.') };
const feature_item = { icon: 'leaf', title: 'Bois local', body: 'Des essences françaises, séchées naturellement.' };
const team_member = { name: 'Claire Martin', role: 'Ébéniste', photo: image, bio: 'Quinze ans de restauration de mobilier ancien.' };
const testimonial = { quote: 'Une table magnifique, livrée à la date prévue. Un vrai savoir-faire.', author: 'Sophie R.', role: 'Lyon' };
const logo_item = { name: 'Maison Durand' };
const gallery_item = { image, caption: 'Bibliothèque en noyer' };
const pricing_plan = { name: 'Restauration', price: 'Dès 180 €', period: 'par pièce', features: 'Diagnostic offert\nDécapage et finitions\nGarantie 2 ans', cta: link, highlighted: true };
const comparison_row = { feature: 'Bois massif', a: 'Oui', b: 'Non' };
const tab_item = { label: 'Cuisine', body: rich('Façades, plans de travail et rangements sur mesure.') };
const accordion_item = { title: 'Quels sont les délais ?', body: rich('Comptez six à dix semaines selon la pièce.') };
const link_item = { link: { kind: 'url', url: '/', label: 'Nos réalisations' }, description: 'Photos de projets récents' };
const examples = {
  hero, card, text, faq_item, stat_item, step_item, timeline_item, column_item, feature_item, team_member, testimonial,
  logo_item, gallery_item, pricing_plan, comparison_row, tab_item, accordion_item, link_item,
  media: { image, caption: 'Dans les coulisses de l’atelier' },
  cards: { heading: 'Nos métiers', columns: '2', items: [item('card', card, 'a'), item('card', { ...card, title: 'Restauration', body: 'Nous donnons une seconde vie à vos meubles de famille.' }, 'b')] },
  faq: { heading: 'Questions fréquentes', items: [item('faq_item', faq_item, 'a'), item('faq_item', { question: 'Comment demander un devis ?', answer: rich('Envoyez-nous les dimensions et une description de votre projet.') }, 'b')] },
  hero_split: { eyebrow: 'Sur mesure', title: 'Des meubles qui vous ressemblent', text: rich('Conçus avec vous, fabriqués à Lyon.'), image, cta: link, secondary: { kind: 'url', url: '/', label: 'Voir les réalisations' } },
  page_header: { eyebrow: 'Atelier Lumen', title: 'Nos services', intro: 'De la conception à la restauration, un seul atelier pour tous vos projets en bois.' },
  hero_video: { title: "L'atelier en images", subtitle: 'Deux minutes au cœur de la fabrication.', video: { kind: 'url', url: 'https://example.com/video', label: 'Vidéo' }, poster: image },
  text_image: { heading: 'Un savoir-faire transmis', body: rich('Trois générations d’ébénistes ont façonné notre méthode.'), image, link },
  quote: { quote: 'Le bois garde la mémoire de la main qui l’a travaillé.', author: 'Jean Lumen', role: 'Fondateur' },
  stats: { heading: 'En quelques chiffres', items: [item('stat_item', stat_item), item('stat_item', { value: '1 200', label: 'meubles fabriqués' }), item('stat_item', { value: '98 %', label: 'clients satisfaits' })] },
  steps: { heading: 'Comment ça marche', items: [item('step_item', step_item), item('step_item', { title: 'Le dessin', body: 'Nous vous proposons plans et échantillons.' }), item('step_item', { title: 'La fabrication', body: 'Votre meuble prend forme à l’atelier.' })] },
  timeline: { heading: 'Notre histoire', items: [item('timeline_item', timeline_item), item('timeline_item', { date: '2005', title: 'Premier prix régional', body: 'Pour une bibliothèque en noyer.' })] },
  columns: { heading: 'Notre engagement', columns: '2', items: [item('column_item', column_item), item('column_item', { heading: 'Finitions', body: rich('Huiles et cires naturelles, sans solvant.') })] },
  callout: { tone: 'info', title: 'Bon à savoir', body: "L'atelier est ouvert au public le premier samedi de chaque mois." },
  features: { heading: 'Pourquoi nous choisir', intro: 'Un atelier artisanal, des engagements concrets.', items: [item('feature_item', feature_item), item('feature_item', { icon: 'shield', title: 'Garantie 10 ans', body: 'Sur toutes nos fabrications.' }), item('feature_item', { icon: 'clock', title: 'Délais tenus', body: 'Un planning partagé dès la commande.' })] },
  team: { heading: "L'équipe", items: [item('team_member', team_member), item('team_member', { ...team_member, name: 'Paul Roche', role: 'Menuisier' })] },
  testimonials: { heading: 'Ils nous font confiance', items: [item('testimonial', testimonial), item('testimonial', { quote: 'Notre buffet de famille a retrouvé son éclat.', author: 'Marc D.', role: 'Villeurbanne' })] },
  logos: { heading: 'Nos partenaires', items: [item('logo_item', logo_item), item('logo_item', { name: 'Bois & Forêts' }), item('logo_item', { name: 'Archi Lyon' })] },
  gallery: { heading: 'Réalisations', columns: '3', items: [item('gallery_item', gallery_item), item('gallery_item', { image, caption: 'Table en chêne' }), item('gallery_item', { image, caption: 'Cuisine sur mesure' })] },
  cta_banner: { title: 'Un projet en tête ?', text: 'Parlons-en autour d’un café à l’atelier.', primary: { kind: 'url', url: '/', label: 'Demander un devis' }, tone: 'accent' },
  pricing: { heading: 'Tarifs', intro: 'Des prix clairs, un devis gratuit.', items: [item('pricing_plan', { ...pricing_plan, highlighted: false, name: 'Conseil', price: 'Gratuit', period: '', features: 'Visite\nDevis détaillé' }), item('pricing_plan', pricing_plan)] },
  comparison: { heading: 'Massif ou aggloméré ?', label_a: 'Atelier Lumen', label_b: 'Grande surface', items: [item('comparison_row', comparison_row), item('comparison_row', { feature: 'Réparable', a: 'Oui', b: 'Rarement' })] },
  contact: { heading: 'Nous trouver', text: 'Sur rendez-vous du mardi au samedi.', email: 'bonjour@atelier-lumen.example', phone: '04 78 00 00 00', address: '12 rue des Artisans\n69004 Lyon', hours: 'Mar–Sam : 9 h – 18 h' },
  newsletter: { title: 'La lettre de l’atelier', text: 'Un e-mail par saison, nos nouvelles créations.', button_label: "S'inscrire", action: { kind: 'url', url: '/', label: "S'inscrire" }, privacy: 'Désinscription en un clic.' },
  video: { title: 'Visite de l’atelier', video: { kind: 'url', url: 'https://example.com/video', label: 'Vidéo' }, poster: image, caption: '2 min 30' },
  map: { title: 'Accès', address: '12 rue des Artisans\n69004 Lyon', directions: 'Métro C, arrêt Croix-Rousse.' },
  embed: { title: 'Notre catalogue PDF', text: 'Toutes nos essences et finitions.', link: { kind: 'url', url: 'https://example.com/catalogue', label: 'Catalogue' } },
  tabs: { heading: 'Nos domaines', items: [item('tab_item', tab_item), item('tab_item', { label: 'Salon', body: rich('Bibliothèques, buffets et tables basses.') })] },
  accordion: { heading: 'Détails', items: [item('accordion_item', accordion_item), item('accordion_item', { title: 'Livrez-vous ?', body: rich('Oui, dans toute la région lyonnaise.') })] },
  table: { heading: 'Essences', rows: 'Essence;Origine;Teinte\nChêne;France;Blond\nNoyer;France;Brun', header: true, caption: 'Disponibilités 2027' },
  experiment: { a: [item('cta_banner', { title: 'Un projet ? Parlons-en', tone: 'accent', primary: link })], b: [item('cta_banner', { title: 'Votre devis en 48 h', tone: 'dark', primary: link })] },
  form: { heading: 'Parlons de votre projet', text: 'Nous répondons sous 48 heures.', items: [item('form_field', { label: 'Votre nom', kind: 'text', required: true }), item('form_field', { label: 'E-mail', kind: 'email', required: true }), item('form_field', { label: 'Votre message', kind: 'textarea' })] },
  form_field: { label: 'Votre nom', kind: 'text', required: true },
  divider: { style: 'ornament' },
  breadcrumb: { items: [item('link_item', { link: { kind: 'url', url: '/', label: 'Accueil' } }), item('link_item', { link: { kind: 'url', url: '/services', label: 'Services' } })] },
  toc: { title: 'Sommaire' },
  link_list: { heading: 'Ressources', items: [item('link_item', link_item), item('link_item', { link: { kind: 'url', url: '/', label: 'Guide d’entretien' }, description: 'PDF, 4 pages' })] },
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
    root.querySelectorAll('details').forEach((d, i) => { if (i === 0) d.open = true; });
  }
  const notify = () => parent.postMessage({
    type: 'epic:example-ready', key, height: root.getBoundingClientRect().height,
  }, origin);
  // The host keeps the frame hidden until this acknowledgement. Some browsers
  // suspend ResizeObserver callbacks while the frame has no layout.
  notify();
  new ResizeObserver(notify).observe(root);
});
