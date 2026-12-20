// IA2 — agency acceptance run with the real model (no dependency, Node ≥ 20).
// From a brief to a tailored site: on an EpicCMS template (A), then on a duplicate of
// that client's space for another client (B). Measures time to the first preview,
// turn durations and the corrections needed to pass an objective acceptance grid.
// Fictional data only. Usage:
//   node tests/recette/ia2.mjs <credentials.json> <outdir>
// The server must run with EPICCMS_ASSISTANT=claude-code (and EPICCMS_REVIEW_BROWSER).
import { readFileSync, writeFileSync, mkdirSync } from 'node:fs';

const [credsPath, out] = process.argv.slice(2);
const creds = JSON.parse(readFileSync(credsPath, 'utf8'));
const BASE = process.env.EPICCMS_URL || 'http://localhost:8080';
const MAX_CORRECTIONS = 3;
mkdirSync(out, { recursive: true });

let cookie = '';
let csrf = '';
async function api(method, path, body) {
  const res = await fetch(`${BASE}/api/v1${path}`, {
    method,
    headers: { 'content-type': 'application/json', cookie, 'x-csrf-token': csrf },
    body: body ? JSON.stringify(body) : undefined,
  });
  const set = res.headers.getSetCookie?.() || [];
  if (set.length) cookie = set.map((c) => c.split(';')[0]).join('; ');
  const text = await res.text();
  if (!res.ok) throw new Error(`${method} ${path} ${res.status} ${text.slice(0, 400)}`);
  return text ? JSON.parse(text) : null;
}

/** One chat turn, followed live: returns the response and the timings of its events. */
async function turn(space, messages) {
  const stream = crypto.randomUUID();
  const t0 = performance.now();
  const timings = { firstPreview: null, steps: 0, shots: 0, rejected: 0 };
  const controller = new AbortController();
  const sse = await fetch(`${BASE}/api/v1/spaces/${space}/assistant/streams/${stream}`, {
    headers: { cookie }, signal: controller.signal,
  });
  if (!sse.ok) throw new Error(`Flux SSE : HTTP ${sse.status}`);
  const reader = (async () => {
    const decoder = new TextDecoder();
    let buf = '';
    for await (const chunk of sse.body) {
      buf += decoder.decode(chunk, { stream: true });
      let i;
      while ((i = buf.indexOf('\n\n')) >= 0) {
        const line = buf.slice(0, i).split('\n').find((l) => l.startsWith('data: '));
        buf = buf.slice(i + 2);
        if (!line) continue;
        const e = JSON.parse(line.slice(6));
        if (e.type === 'site' && timings.firstPreview === null) timings.firstPreview = (performance.now() - t0) / 1000;
        if (e.type === 'step') timings.steps++;
        if (e.type === 'shot') timings.shots++;
        if (e.type === 'step_end' && e.error) timings.rejected++;
        if (e.type === 'done') return;
      }
    }
  })();
  let timeout;
  try {
    const [r] = await Promise.all([
      api('POST', `/spaces/${space}/assistant/chat`, { messages, stream }).then(response => {
        timings.seconds = (performance.now() - t0) / 1000;
        timeout = setTimeout(() => controller.abort(), 3000);
        return response;
      }),
      reader.catch(error => { if (!controller.signal.aborted) throw error; }),
    ]);
    return { r, timings };
  } finally {
    clearTimeout(timeout);
    controller.abort();
  }
}

const text = (v) => JSON.stringify(v ?? '').toLowerCase();

/** Objective acceptance grid on a staged site proposal. */
function grade(site, brief, forbidden) {
  const all = text(site);
  const pages = site?.pages || [];
  const checks = [];
  const check = (name, ok, detail = '') => checks.push({ name, ok, detail });
  check('proposition de site', brief.pages ? pages.length === brief.pages : pages.length >= 2 && pages.length <= 8, `${pages.length} pages`);
  for (const c of brief.contacts) check(`coordonnée « ${c} »`, all.includes(c.toLowerCase()));
  for (const s of brief.services) check(`service « ${s} »`, all.includes(s.toLowerCase()));
  check('nom du client', all.includes(brief.name.toLowerCase()));
  check('aucun prix inventé', !/\d\s?(€|euros?)/i.test(JSON.stringify(site)));
  check('aucun témoignage', !all.includes('"testimonial'));
  check('pages variées', new Set(pages.flatMap((p) => (p.fields.body || []).map((b) => b.component))).size >= 4);
  for (const f of forbidden) check(`aucune trace de « ${f} »`, !all.includes(f.toLowerCase()));
  return checks;
}

/** Placeholders and other clients' names left in the drafts once the plan is applied. */
async function drafts(space, forbidden) {
  const list = await api('GET', `/spaces/${space}/contents?limit=100`);
  const found = [];
  const pages = [];
  for (const c of list.data) {
    const doc = await api('GET', `/spaces/${space}/contents/${c.id}`);
    if (c.type === 'page') pages.push({ key: c.path, name: c.name, fields: doc.document.fields });
    const t = text([c.name, c.path, doc.document]);
    for (const f of forbidden) if (t.includes(f.toLowerCase())) found.push(`${c.path} : ${f}`);
  }
  return { pages, found };
}

async function scenario(label, space, brief, forbidden, tasteRequest) {
  const log = { label, space, turns: [] };
  const history = [{ role: 'user', content: brief.text }];
  // Page edits only preview the changed subset. Apply each turn to the isolated
  // drafts so the next turn can read them and the grid covers the whole site.
  async function run(kind, request) {
    if (request) history.push({ role: 'user', content: request });
    const { r, timings } = await turn(space, history);
    const proposal = r.plan?.site ?? r.plan?.preview;
    const entry = { kind, request, ...timings, reply: r.reply, previewPages: proposal?.pages.length };
    log.turns.push(entry);
    writeFileSync(`${out}/${space}-${log.turns.length}-plan.json`, JSON.stringify(r, null, 1));
    if (!r.plan) throw new Error(`${space}: aucun plan : ${r.reply}`);
    if (kind === 'brief') {
      if (!proposal?.pages.length) throw new Error(`${space}: aperçu absent`);
      entry.previewChecks = grade(proposal, brief, forbidden);
    }
    const applied = await api('POST', `/spaces/${space}/assistant/plans/${r.plan.id}/apply`, {});
    entry.actions = applied.applied.length;
    if (!entry.actions || applied.failed) throw new Error(`${space}: application incomplète`);
    const { pages, found } = await drafts(space, forbidden);
    log.leftovers = found;
    const checks = grade({ pages }, brief, forbidden);
    checks.push({ name: 'brouillons sans restes', ok: !found.length, detail: found.join(' ; ') });
    entry.checks = checks;
    history.push({ role: 'assistant', content: `${r.reply.slice(0, 3700)}\nPlan appliqué aux brouillons.` });
    writeFileSync(`${out}/${space}-turns.json`, JSON.stringify(log, null, 1));
    return checks;
  }
  let checks = await run('brief');
  let corrections = 0;
  while (checks.some((c) => !c.ok) && corrections < MAX_CORRECTIONS) {
    const missing = checks.filter((c) => !c.ok).map((c) => `${c.name} ${c.detail}`).join(' ; ');
    checks = await run('correction', `Il reste des écarts à corriger : ${missing}. Corrige-les sans changer le reste.`);
    corrections++;
  }
  log.correctionsNeeded = corrections;
  log.accepted = checks.every((c) => c.ok);
  log.checks = checks;
  // a taste request, as a client would make: measures a quick revision
  log.checksAfterTaste = await run('retouche client', tasteRequest);
  return log;
}

const login = await api('POST', '/auth/login', { email: creds.users.admin.email, password: creds.users.admin.password });
csrf = login.csrfToken;
const stamp = Date.now().toString(36);
const TEMPLATE_PLACEHOLDERS = ['Votre promesse en une phrase', 'Votre activité', 'Expliquez en deux lignes'];

// A — an EpicCMS template for a first fictional client
const clientA = {
  name: 'Maison Ferrand',
  pages: 4,
  services: ['couverture', 'zinguerie', 'isolation de toiture', 'démoussage'],
  contacts: ['contact@maison-ferrand.example', '02 40 00 00 00', '7 rue des Ardoisiers'],
};
clientA.text = `Adapte les pages de cet espace pour Maison Ferrand, couvreur-zingueur à Nantes depuis 1998 : couverture en ardoise et tuile, zinguerie, isolation de toiture, démoussage. Clients : particuliers et syndics. Ton rassurant et artisanal. Contact : contact@maison-ferrand.example, 02 40 00 00 00, 7 rue des Ardoisiers, 44000 Nantes. Garde les quatre pages du modèle.`;
const spaceA = `ia2-ferrand-${stamp}`;
await api('POST', '/project-templates/vitrine/create', { organization: 'recette', name: 'IA2 Maison Ferrand', slug: spaceA, locales: ['fr-FR'] });
await api('PUT', `/spaces/${spaceA}/assistant/consent`);
const a = await scenario('A — modèle EpicCMS « Site vitrine »', spaceA, clientA, TEMPLATE_PLACEHOLDERS, 'Le client trouve le site trop sombre : rends-le plus clair et plus lumineux, sans rien changer d’autre.');

// B — the same space duplicated for another client in another trade
const clientB = {
  name: 'Clinique vétérinaire des Tilleuls',
  services: ['consultations', 'chirurgie', 'urgences', 'NAC'],
  contacts: ['accueil@clinique-tilleuls.example', '02 99 00 00 00', '12 allée des Tilleuls'],
};
clientB.text = `Cet espace reprend le site d’un autre client. Adapte toutes les pages pour la Clinique vétérinaire des Tilleuls à Rennes : consultations, chirurgie, urgences sur rendez-vous téléphonique, soins des NAC (nouveaux animaux de compagnie). Équipe de trois vétérinaires. Ton chaleureux et rassurant. Contact : accueil@clinique-tilleuls.example, 02 99 00 00 00, 12 allée des Tilleuls, 35000 Rennes. Il ne doit rester aucune trace de l’ancien client.`;
const dup = await api('POST', `/spaces/${spaceA}/duplicate`, { name: 'IA2 Clinique des Tilleuls', slug: `ia2-tilleuls-${stamp}`, includeContents: true });
const spaceB = dup.space.slug;
await api('PUT', `/spaces/${spaceB}/assistant/consent`);
const b = await scenario('B — espace dupliqué d’un autre client', spaceB, clientB, ['Ferrand', 'couvreur', 'ardoise', ...TEMPLATE_PLACEHOLDERS], 'Le client veut moins d’animations et une ambiance plus douce.');

writeFileSync(`${out}/ia2-results.json`, JSON.stringify({ date: new Date().toISOString(), a, b }, null, 1));
for (const s of [a, b]) {
  console.log(`\n${s.label} (${s.space})`);
  for (const t of s.turns) console.log(`  ${t.kind}: ${t.seconds.toFixed(0)} s, premier aperçu ${t.firstPreview?.toFixed(0) ?? '—'} s, étapes ${t.steps}, captures ${t.shots}, refus ${t.rejected}`);
  console.log(`  corrections nécessaires : ${s.correctionsNeeded}, acceptée : ${s.accepted}`);
  console.log(`  échecs : ${s.checks.filter((c) => !c.ok).map((c) => c.name).join(' ; ') || 'aucun'}`);
  console.log(`  après retouche client : ${s.checksAfterTaste?.filter((c) => !c.ok).map((c) => c.name).join(' ; ') || 'grille toujours validée'}`);
  console.log(`  actions par tour : ${s.turns.map(t => t.actions)} ; restes : ${s.leftovers.join(' | ') || 'aucun'}`);
  if (!s.accepted || s.checksAfterTaste.some(c => !c.ok) || s.turns[0].firstPreview === null) process.exitCode = 1;
}
