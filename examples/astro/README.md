# Exemple Astro

Rendu serveur (`@astrojs/node`) sans framework côté navigateur. L’aperçu fonctionne en mode
rechargement : après chaque sauvegarde, le fragment `/epic-preview` rend le brouillon.

```powershell
npm ci
$env:EPICCMS_DELIVERY_TOKEN = 'ecms_dlv_…'; $env:ASTRO_TELEMETRY_DISABLED = '1'
npm run check; npm run build
$env:PORT = '4400'; npm start       # http://localhost:4400
```

| Fichier | Rôle |
|---|---|
| `src/lib/cms.ts` | Configuration, Delivery API, Preview API, liste des blocs déclarés |
| `src/components/Blocks.astro` | Rendu typé des blocs (une branche par bloc) |
| `src/components/Richtext.astro`, `Inline.astro` | Texte riche échappé par Astro |
| `src/pages/[...slug].astro` | Toutes les pages et le script d’aperçu |
| `src/pages/epic-preview.astro` | Fragment HTML du brouillon (POST, jeton d’aperçu en en-tête) |
