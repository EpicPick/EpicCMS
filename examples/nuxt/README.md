# Exemple Nuxt

Rendu serveur des pages publiées, aperçu incrémental côté client.

```powershell
npm ci
Copy-Item .env.example .env         # puis renseignez NUXT_EPICCMS_DELIVERY_TOKEN
npm run build
$env:PORT = '4300'; npm start       # http://localhost:4300
```

| Fichier | Rôle |
|---|---|
| `server/api/page.get.ts` | Relais de la Delivery API : le jeton reste dans la configuration privée |
| `app/epic/blocks.ts` | Rendu typé des blocs (`EpicRenderers`, fonctions `h()`) et du texte riche, sans `v-html` |
| `app/pages/[...slug].vue` | Toutes les pages ; `?epic_preview` bascule en aperçu |
| `app/components/EpicPreview.client.vue` | Bridge, `fetchDraft`, re-rendu à chaque frappe |
| `app/epic/epiccms.ts` | Types générés (`npm run types`) |

La télémétrie Nuxt est désactivée dans `nuxt.config.ts`.
