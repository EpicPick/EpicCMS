# Exemple Next.js

App Router, rendu serveur des pages publiées, aperçu incrémental côté client.

```powershell
npm ci
Copy-Item .env.example .env.local   # puis renseignez EPICCMS_DELIVERY_TOKEN
$env:NEXT_TELEMETRY_DISABLED = '1'
npm run build
npm start                           # http://localhost:4200
```

| Fichier | Rôle |
|---|---|
| `src/lib/cms.ts` | Lecture de la Delivery API côté serveur (jeton jamais envoyé au navigateur) |
| `src/components/blocks.tsx` | Rendu typé des blocs (`EpicRenderers`) et du texte riche |
| `src/app/[[...slug]]/page.tsx` | Toutes les pages ; `?epic_preview` bascule en aperçu |
| `src/app/preview.tsx` | Composant client : bridge, `fetchDraft`, re-rendu à chaque frappe |
| `src/epiccms.ts` | Types générés (`npm run types` avec `EPICCMS_URL`, `EPICCMS_SPACE`, `EPICCMS_TOKEN`) |

Ajouter un bloc : écrivez son rendu dans `renderers` (le compilateur impose les champs du
schéma) ; il est automatiquement déclaré à EpicCMS par `createEpicCMS`.
