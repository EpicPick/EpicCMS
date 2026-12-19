# Exemple Symfony / Twig

Symfony 8.2, Twig et HttpClient (PHP 8.4). L’aperçu fonctionne en mode rechargement : après
chaque sauvegarde, `POST /epic-preview` rend le brouillon avec Twig.

Sans PHP installé, avec Docker :

```powershell
docker run --rm -v "${PWD}:/app" -w /app composer:2 composer install
$env:EPICCMS_DELIVERY_TOKEN = 'ecms_dlv_…'
docker compose up                   # http://localhost:4500
```

Avec PHP 8.4 : `composer install`, renseignez `EPICCMS_DELIVERY_TOKEN` et `APP_SECRET` dans
`.env.local` (voir `.env.local.example`), puis `php -S localhost:4500 -t public`.

| Fichier | Rôle |
|---|---|
| `src/Cms/Client.php` | Delivery API et Preview API ; liste des blocs déclarés (`SITE_BLOCKS`) |
| `src/Controller/SiteController.php` | Toutes les pages, aperçu et fragment `/epic-preview` |
| `templates/epic/macros.html.twig` | Rendu des blocs et du texte riche (échappement automatique de Twig) |
| `templates/epic/preview.html.twig` | Script d’aperçu |

`EPICCMS_URL` est l’origine vue par le navigateur ; `EPICCMS_API_URL` celle vue par le
serveur (différente dans Docker : `http://host.docker.internal:8080`).
