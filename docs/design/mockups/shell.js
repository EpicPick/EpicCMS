// Mockup helper: renders the navigation rail and applies ?theme=dark.
const params = new URLSearchParams(location.search);
if (params.get('theme') === 'dark') document.documentElement.dataset.theme = 'dark';
const icon = (d) => `<svg class="nav-icon" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${d}</svg>`;
const I = {
  home: icon('<path d="M3 11l9-7 9 7v9a1 1 0 0 1-1 1h-5v-6H9v6H4a1 1 0 0 1-1-1z"/>'),
  content: icon('<path d="M4 4h16v16H4z"/><path d="M8 9h8M8 13h8M8 17h5"/>'),
  schema: icon('<rect x="3" y="3" width="7" height="7" rx="1.5"/><rect x="14" y="3" width="7" height="7" rx="1.5"/><rect x="3" y="14" width="7" height="7" rx="1.5"/><path d="M17.5 14v7M14 17.5h7"/>'),
  media: icon('<rect x="3" y="4" width="18" height="16" rx="2"/><circle cx="9" cy="10" r="2"/><path d="M21 16l-5-5-9 9"/>'),
  agents: icon('<rect x="5" y="8" width="14" height="11" rx="3"/><path d="M12 4v4M9 13h.01M15 13h.01M9.5 16h5"/>'),
  settings: icon('<circle cx="12" cy="12" r="3"/><path d="M19.4 15a1.6 1.6 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.6 1.6 0 0 0-2.7 1.1V21a2 2 0 1 1-4 0v-.1a1.6 1.6 0 0 0-2.7-1.1l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1A1.6 1.6 0 0 0 3.6 15H3a2 2 0 1 1 0-4h.1a1.6 1.6 0 0 0 1.1-2.7l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1A1.6 1.6 0 0 0 9 4.6V4a2 2 0 1 1 4 0v.1a1.6 1.6 0 0 0 2.7 1.1l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.6 1.6 0 0 0 1.1 2.7h.1a2 2 0 1 1 0 4z"/>'),
  audit: icon('<path d="M12 8v4l3 2"/><circle cx="12" cy="12" r="9"/>'),
};
window.ICONS = I;
const rail = document.querySelector('.rail[data-active]');
if (rail) {
  const a = rail.dataset.active;
  const link = (k, label, count) => `<a class="nav-link${a === k ? ' active' : ''}" href="#">${I[k]}<span>${label}</span>${count ? `<span class="nav-count">${count}</span>` : ''}</a>`;
  rail.innerHTML = `
    <div class="brand"><span class="brand-mark">E</span>EpicCMS</div>
    <button class="space-switch"><span class="space-dot"></span><span class="grow"><strong>Atelier Lumen</strong><br><span class="xs" style="opacity:.6">lumen-site · fr-FR</span></span>▾</button>
    ${link('home', 'Accueil')}
    ${link('content', 'Contenus', 128)}
    ${link('schema', 'Composants', 14)}
    ${link('media', 'Médias')}
    <div class="rail-label">Pilotage</div>
    ${link('agents', 'Agents', 3)}
    ${link('audit', 'Journal')}
    ${link('settings', 'Paramètres')}
    <div class="rail-footer"><span class="avatar">CM</span><span class="grow small"><strong>Camille M.</strong><br><span style="opacity:.6">Propriétaire</span></span></div>`;
}
